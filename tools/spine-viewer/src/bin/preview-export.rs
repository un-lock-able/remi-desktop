//! Exports all Remi preview state animations as white-matted 180x180 RGBA PNG sequences,
//! ready to be encoded into transparent preview GIFs with `ffmpeg`.
//!
//!     cargo run --release --bin preview-export -- --out-dir /tmp/remi-frames
//!
//! Why white-matted:
//! GIF only supports 1-bit transparency. Rendering semi-transparent edges and the `light` glow
//! over a transparent/black canvas turns low-alpha pixels dark when quantized to GIF. Rendering
//! over pure white keeps anti-aliased edges and additive glow clean on light backgrounds while
//! using the character silhouette alpha to keep the surrounding background transparent.

use std::path::PathBuf;

use macroquad::prelude::*;
use rusty_spine::controller::SkeletonController;
use rusty_spine::{AnimationStateData, Physics, SkeletonData};
use spine_viewer::{bounds, draw_world, load_data};

const STEP: f32 = 1.0 / 60.0;
const SUPERSAMPLE: u32 = 4;

struct StateSpec {
    name: &'static str,
    tracks: &'static [&'static str],
    grayscale: bool,
}

const STATES: &[StateSpec] = &[
    StateSpec { name: "idle", tracks: &["a"], grayscale: false },
    StateSpec { name: "offline", tracks: &["a"], grayscale: true },
    StateSpec { name: "viewing", tracks: &["a_win"], grayscale: false },
    StateSpec { name: "thinking", tracks: &["b"], grayscale: false },
    StateSpec { name: "proud", tracks: &["c"], grayscale: false },
    StateSpec { name: "writing", tracks: &["d"], grayscale: false },
    StateSpec { name: "waiting-for-input", tracks: &["e"], grayscale: false },
    StateSpec { name: "background", tracks: &["a", "light"], grayscale: false },
];

struct Options {
    asset_dir: PathBuf,
    out_dir: PathBuf,
    size: u32,
    fps: u32,
    margin: f32,
}

fn parse_args() -> Options {
    let mut opts = Options {
        asset_dir: PathBuf::from("../../assets/pets/remi/spine"),
        out_dir: PathBuf::from("preview-frames"),
        size: 180,
        fps: 15,
        margin: 0.04,
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let value = || {
            args.get(i + 1)
                .unwrap_or_else(|| panic!("{} needs a value", args[i]))
                .clone()
        };
        match args[i].as_str() {
            "--asset-dir" => opts.asset_dir = value().into(),
            "--out-dir" => opts.out_dir = value().into(),
            "--size" => opts.size = value().parse().expect("--size must be a number"),
            "--fps" => opts.fps = value().parse().expect("--fps must be a number"),
            "--margin" => opts.margin = value().parse().expect("--margin must be a number"),
            "--help" | "-h" => {
                println!(
                    "usage: preview-export [--asset-dir DIR] [--out-dir DIR] [--size PX] [--fps N] [--margin FRAC]"
                );
                std::process::exit(0);
            }
            other => panic!("unknown argument {other}"),
        }
        i += 2;
    }
    opts
}

fn window_conf() -> Conf {
    Conf {
        window_title: "preview-export".to_owned(),
        window_width: 320,
        window_height: 200,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let opts = parse_args();
    let (skeleton_data, animations) = load_data(&opts.asset_dir, FilterMode::Linear);

    let duration_of = |name: &str| -> f32 {
        animations
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("animation {name:?} not found"))
            .1
    };

    // Measure unified framing across all non-light poses with physics running.
    let (centre, extent) = measure_union_fit(&skeleton_data, &duration_of, opts.margin);
    println!(
        "unified fit: centre=({:.1}, {:.1}), extent={:.1}",
        centre.x, centre.y, extent
    );

    let ss = opts.size * SUPERSAMPLE;
    let target = render_target(ss, ss);
    let frame_dt = 1.0 / opts.fps as f32;

    for spec in STATES {
        let state_dir = opts.out_dir.join(spec.name);
        std::fs::create_dir_all(&state_dir).expect("failed to create output dir");

        let base_duration = duration_of(spec.tracks[0]);
        let num_frames = (base_duration * opts.fps as f32).round().max(1.0) as u32;
        let has_light = spec.tracks.contains(&"light");

        let mut ctrl = new_controller(&skeleton_data, spec.tracks);
        // Warm up one full cycle so physics (hair, ribbons) are in steady-state looping motion.
        step_by(&mut ctrl, base_duration);

        // Separate controller on track 0 only for clean silhouette alpha when `light` is layered.
        let mut mask_ctrl = if has_light {
            let mut c = new_controller(&skeleton_data, &[spec.tracks[0]]);
            step_by(&mut c, base_duration);
            Some(c)
        } else {
            None
        };

        for f in 0..num_frames {
            if f > 0 {
                step_by(&mut ctrl, frame_dt);
                if let Some(mc) = mask_ctrl.as_mut() {
                    step_by(mc, frame_dt);
                }
            }
            ctrl.update(0.0, Physics::Update);
            let over_white = render_into(&target, &mut ctrl, centre, extent, WHITE);

            let alpha_ss = if let Some(mc) = mask_ctrl.as_mut() {
                mc.update(0.0, Physics::Update);
                let mb = render_into(&target, mc, centre, extent, BLACK);
                let mw = render_into(&target, mc, centre, extent, WHITE);
                extract_alpha(&mb, &mw)
            } else {
                let over_black = render_into(&target, &mut ctrl, centre, extent, BLACK);
                extract_alpha(&over_black, &over_white)
            };

            let mut small = downsample_white_matted(&over_white, &alpha_ss, ss, opts.size);
            if spec.grayscale {
                to_grayscale(&mut small);
            }

            let image = Image {
                bytes: small,
                width: opts.size as u16,
                height: opts.size as u16,
            };
            let out_path = state_dir.join(format!("frame_{f:04}.png"));
            image.export_png(&out_path.to_string_lossy());
        }
        println!(
            "exported {}: {} frames ({:.2}s @ {}fps)",
            spec.name, num_frames, base_duration, opts.fps
        );
    }

    std::process::exit(0);
}

fn new_controller(skeleton_data: &std::sync::Arc<SkeletonData>, tracks: &[&str]) -> SkeletonController {
    let mut ctrl = SkeletonController::new(
        skeleton_data.clone(),
        std::sync::Arc::new(AnimationStateData::new(skeleton_data.clone())),
    );
    for (idx, name) in tracks.iter().enumerate() {
        ctrl.animation_state
            .set_animation_by_name(idx, name, true)
            .unwrap_or_else(|_| panic!("animation {name:?} missing"));
    }
    ctrl
}

fn step_by(ctrl: &mut SkeletonController, mut remaining: f32) {
    while remaining > 1e-6 {
        let dt = STEP.min(remaining);
        ctrl.update(dt, Physics::Update);
        remaining -= dt;
    }
}

fn measure_union_fit(
    skeleton_data: &std::sync::Arc<SkeletonData>,
    duration_of: &dyn Fn(&str) -> f32,
    margin: f32,
) -> (Vec2, f32) {
    let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
    let (mut max_x, mut max_y) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    let fit_step = 1.0 / 30.0;

    for anim in ["a", "a_win", "b", "c", "d", "e"] {
        let mut ctrl = new_controller(skeleton_data, &[anim]);
        let dur = duration_of(anim);
        // Warm up + measure one full loop.
        step_by(&mut ctrl, dur);
        let steps = (dur / fit_step).ceil() as u32;
        for i in 0..=steps {
            if i > 0 {
                step_by(&mut ctrl, fit_step);
            }
            ctrl.update(0.0, Physics::Update);
            let (x0, y0, x1, y1) = bounds(&mut ctrl);
            min_x = min_x.min(x0);
            min_y = min_y.min(y0);
            max_x = max_x.max(x1);
            max_y = max_y.max(y1);
        }
    }

    let (w, h) = (max_x - min_x, max_y - min_y);
    let extent = w.max(h) * (1.0 + margin * 2.0);
    let centre = vec2((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);
    (centre, extent)
}

fn render_into(
    target: &RenderTarget,
    controller: &mut SkeletonController,
    centre: Vec2,
    extent: f32,
    background: Color,
) -> Vec<u8> {
    set_camera(&Camera2D {
        target: centre,
        zoom: vec2(2.0 / extent, 2.0 / extent),
        render_target: Some(target.clone()),
        ..Default::default()
    });
    clear_background(background);
    draw_world(controller);
    set_default_camera();
    target.texture.get_texture_data().bytes
}

fn extract_alpha(black: &[u8], white: &[u8]) -> Vec<f32> {
    let n = black.len() / 4;
    let mut alpha = Vec::with_capacity(n);
    for i in 0..n {
        let p = i * 4;
        let a: f32 = (0..3)
            .map(|c| 1.0 - (white[p + c] as f32 - black[p + c] as f32) / 255.0)
            .sum::<f32>()
            / 3.0;
        alpha.push(a.clamp(0.0, 1.0));
    }
    alpha
}

/// Box-downsamples the white-matted RGB and silhouette alpha from `size` to `target`.
fn downsample_white_matted(over_white: &[u8], alpha_ss: &[f32], size: u32, target: u32) -> Vec<u8> {
    let n = (size / target) as usize;
    let n2 = (n * n) as f32;
    let (size, target) = (size as usize, target as usize);
    let mut out = Vec::with_capacity(target * target * 4);
    for ty in 0..target {
        for tx in 0..target {
            let (mut r, mut g, mut b, mut a) = (0f32, 0f32, 0f32, 0f32);
            for sy in ty * n..(ty + 1) * n {
                for sx in tx * n..(tx + 1) * n {
                    let idx = sy * size + sx;
                    let p = idx * 4;
                    r += over_white[p] as f32;
                    g += over_white[p + 1] as f32;
                    b += over_white[p + 2] as f32;
                    a += alpha_ss[idx];
                }
            }
            out.push((r / n2).round().clamp(0.0, 255.0) as u8);
            out.push((g / n2).round().clamp(0.0, 255.0) as u8);
            out.push((b / n2).round().clamp(0.0, 255.0) as u8);
            out.push(((a / n2) * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    out
}

fn to_grayscale(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let y = (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32)
            .round()
            .clamp(0.0, 255.0) as u8;
        px[0] = y;
        px[1] = y;
        px[2] = y;
    }
}
