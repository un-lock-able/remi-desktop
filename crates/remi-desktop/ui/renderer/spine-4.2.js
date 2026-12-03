import { assetUrl, readAsset, readJson } from "../pet-pack.js";
import { spine } from "../vendor/spine-webgl.js";

const RUNTIME_VERSION = "4.2";

/** @typedef {import("../pet-pack.js").SpinePose} SpinePose */
/** @typedef {import("../pet-pack.js").SpineAsset} SpineAsset */
/** @typedef {import("./spine.js").Player} Player */

/// Seconds of cross-fade between two poses. Spine's `AnimationState` blends bone-for-bone, which
/// is the thing a CSS crossfade between bitmaps structurally cannot do.
const MIX_SECONDS = 0.25;

/// Fraction of the window kept clear around the fitted skeleton. The fit itself now runs the
/// physics (see `measureFit`), so this is no longer what keeps the hair off the window edge —
/// what it covers is the one thing the fit cannot sample: a cross-fade between two poses, which
/// blends bones into positions neither animation reaches on its own. Measured over every ordered
/// pair of poses, the worst of those overshoots the fitted box by 5.4 world units, and 6 % of
/// the window is about twice that.
const MARGIN = 0.06;

/// Seconds per step when measuring the framing. Coarser than a frame: the extents come out the
/// same as at 1/60 to within a tenth of a world unit, for half the work.
const FIT_STEP_SECONDS = 1 / 30;

/// A backgrounded webview hands back a multi-second `requestAnimationFrame` gap. Feeding that to
/// the physics solver detonates it, so clamp the step.
const MAX_STEP_SECONDS = 0.1;

/**
 * @param {HTMLElement} root
 * @param {SpineAsset} asset
 * @param {readonly SpinePose[]} poses
 * @returns {Promise<Player>}
 */
export async function mount(root, asset, poses) {
  const json = await readJson(asset.skeleton);
  const exportVersion = json?.skeleton?.spine;
  if (typeof exportVersion !== "string" || exportVersion.split(".").slice(0, 2).join(".") !== RUNTIME_VERSION) {
    throw new Error(`Declared Spine ${asset.runtimeVersion}, but the skeleton export is ${exportVersion ?? "missing its version"}`);
  }

  const atlas = new spine.TextureAtlas(await (await readAsset(asset.atlas)).text());
  if (!atlas.pages.length) throw new Error(`No pages in ${asset.atlas.pathname}`);
  const images = await Promise.all(atlas.pages.map(({ name }) => loadPage(name, asset.atlas)));
  const canvas = document.createElement("canvas");
  let context;
  let renderer;
  const textures = [];

  let raf = 0;
  let lastFrame = 0;
  let disposed = false;
  let viewport = { width: 0, height: 0, dpr: 0 };
  let currentPose;
  let skeleton;
  let animationState;
  let fit;

  try {
    // The framebuffer composites correctly through the transparent system webview.
    context = new spine.ManagedWebGLRenderingContext(canvas, {
      alpha: true,
      premultipliedAlpha: true,
      antialias: true,
    });
    if (!context.gl) throw new Error("No WebGL context");

    for (const [index, page] of atlas.pages.entries()) {
      const texture = new spine.GLTexture(context, images[index]);
      textures.push(texture);
      page.setTexture(texture);
    }
    const skeletonData = new spine.SkeletonJson(
      new spine.AtlasAttachmentLoader(atlas),
    ).readSkeletonData(json);
    skeleton = new spine.Skeleton(skeletonData);
    const stateData = new spine.AnimationStateData(skeletonData);
    stateData.defaultMix = MIX_SECONDS;
    animationState = new spine.AnimationState(stateData);
    fit = measureFit(skeletonData, poses);
    renderer = new spine.SceneRenderer(canvas, context);

    root.appendChild(canvas);
    document.addEventListener("visibilitychange", onVisibilityChange);
    return { play, dispose };
  } catch (err) {
    dispose();
    throw err;
  }

  function play(pose, { transition = true } = {}) {
    if (disposed || samePose(pose, currentPose)) return;
    const mix = currentPose && transition ? MIX_SECONDS : 0;
    currentPose = pose;

    pose.tracks.forEach((name, track) => {
      // Preserve the base loop when bringing the background glow in or out.
      if (animationState.getCurrent(track)?.animation.name === name) return;
      animationState.setAnimation(track, name, true).mixDuration = mix;
    });
    // Fading a removed upper track to empty hands its slots back to the tracks below.
    for (let track = pose.tracks.length; track < animationState.tracks.length; track++) {
      if (animationState.getCurrent(track)) animationState.setEmptyAnimation(track, mix);
    }

    start();
  }

  function dispose() {
    if (disposed) return;
    disposed = true;
    stop();
    document.removeEventListener("visibilitychange", onVisibilityChange);
    renderer?.dispose();
    for (const texture of textures) texture.dispose();
    context?.dispose();
    context?.gl?.getExtension("WEBGL_lose_context")?.loseContext();
    canvas.remove();
  }

  function start() {
    if (raf || !currentPose || document.hidden) return;
    lastFrame = 0;
    raf = requestAnimationFrame(frame);
  }

  function stop() {
    cancelAnimationFrame(raf);
    raf = 0;
  }

  function onVisibilityChange() {
    if (document.hidden) stop();
    else start();
  }

  function frame(now) {
    raf = requestAnimationFrame(frame);

    const delta = lastFrame ? Math.min((now - lastFrame) / 1000, MAX_STEP_SECONDS) : 0;
    lastFrame = now;
    resizeIfNeeded();

    animationState.update(delta);
    animationState.apply(skeleton);
    skeleton.update(delta);
    skeleton.updateWorldTransform(spine.Physics.update);

    const gl = context.gl;
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    renderer.begin();
    // Follow the atlas page's premultiplied-alpha flag while compositing into a premultiplied framebuffer.
    renderer.drawSkeleton(skeleton, atlas.pages[0].pma);
    renderer.end();
  }

  // Zoom in device pixels keeps the same framing on both Retina and 1x displays.
  function resizeIfNeeded() {
    const dpr = window.devicePixelRatio || 1;
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    if (width === viewport.width && height === viewport.height && dpr === viewport.dpr) return;
    viewport = { width, height, dpr };

    canvas.width = Math.max(1, Math.round(width * dpr));
    canvas.height = Math.max(1, Math.round(height * dpr));
    context.gl.viewport(0, 0, canvas.width, canvas.height);

    const camera = renderer.camera;
    camera.viewportWidth = canvas.width;
    camera.viewportHeight = canvas.height;
    camera.position.x = fit.x;
    camera.position.y = fit.y;
    camera.zoom =
      Math.max(fit.width / canvas.width, fit.height / canvas.height) / (1 - MARGIN);
  }
}

function samePose(a, b) {
  return Boolean(a && b) &&
    a.tracks.length === b.tracks.length &&
    a.tracks.every((name, index) => name === b.tracks[index]);
}

function loadPage(name, atlasUrl) {
  const url = assetUrl(name, atlasUrl);
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error(`Could not load atlas page ${url.pathname}`));
    image.src = url.href;
  });
}

/// The pose changes the silhouette a lot — `c` throws both arms up — so framing each animation on
/// its own would make Remi jump in size whenever the state changed. Fit the union instead: one
/// scale, chosen once, that nothing overflows.
///
/// The union covers only the animations this renderer plays, not every animation in the file. An
/// unplayed one can reach well outside the others, and including it would shrink Remi on screen to
/// make room for a pose nobody ever sees.
///
/// Every pose is played through once with the physics solver running, which costs on the order of
/// a tenth of a second — once, at mount, after an asset load that takes longer.
function measureFit(skeletonData, poses) {
  const offset = new spine.Vector2();
  const size = new spine.Vector2();
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;

  for (const { tracks } of poses) {
    const animations = tracks.map((name) => {
      const animation = skeletonData.findAnimation(name);
      // A rename in a re-exported asset should fail here, at load, and not as a state that
      // silently never plays.
      if (!animation) throw new Error(`skeleton has no animation "${name}"`);
      return animation;
    });

    // A skeleton of its own per pose, never the one being drawn, and never shared between
    // two measurements: posing a skeleton leaves slot attachments behind — an animation only
    // resets the slots it keys — and it leaves the physics mid-swing, which is state the next
    // animation would start from and the renderer never would.
    const skeleton = new spine.Skeleton(skeletonData);
    const probe = new spine.AnimationState(new spine.AnimationStateData(skeletonData));
    // Looping, and run for a whole cycle, because that is how the pet plays it: the hair reaches
    // its extreme on the swing back into the loop point, which a single pass does not contain.
    tracks.forEach((name, track) => probe.setAnimation(track, name, true));

    // Long enough for the longest layer to come round, and so for every shorter one to as well.
    const duration = Math.max(...animations.map((animation) => animation.duration));
    const steps = Math.ceil(duration / FIT_STEP_SECONDS);
    for (let i = 0; i <= steps; i++) {
      const delta = i === 0 ? 0 : FIT_STEP_SECONDS;
      probe.update(delta);
      probe.apply(skeleton);
      // ⚠️ `Physics.update`, stepped, and not `Physics.none` — which is the bug this replaces.
      // Measuring with the solver frozen gives the pose the animator keyed, and the pet draws
      // the pose the solver produces: in `d` the hair swings 38 world units further left than
      // the keyed extent, which is ~13 % of Remi's width, and it was cropped off at the window
      // edge for the whole of Writing and Replying. Anything physics-driven — hair, ribbons —
      // has to be measured swinging or the framing does not cover where it actually goes.
      skeleton.update(delta);
      skeleton.updateWorldTransform(spine.Physics.update);
      skeleton.getBounds(offset, size);
      if (!(size.x > 0 && size.y > 0)) continue;
      minX = Math.min(minX, offset.x);
      minY = Math.min(minY, offset.y);
      maxX = Math.max(maxX, offset.x + size.x);
      maxY = Math.max(maxY, offset.y + size.y);
    }
  }

  if (!Number.isFinite(minX)) {
    // Nothing measurable — fall back to the setup-pose box the Spine editor recorded in the
    // skeleton header, which is always present.
    const { x, y, width, height } = skeletonData;
    return { x: x + width / 2, y: y + height / 2, width, height };
  }
  return {
    x: (minX + maxX) / 2,
    y: (minY + maxY) / 2,
    width: maxX - minX,
    height: maxY - minY,
  };
}
