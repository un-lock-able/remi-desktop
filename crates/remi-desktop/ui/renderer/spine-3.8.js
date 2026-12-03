import { assetUrl, readAsset, readJson } from "../pet-pack.js";
import { spine } from "../vendor/spine-webgl-3.8.js";

const RUNTIME_VERSION = "3.8";

/** @typedef {import("../pet-pack.js").SpinePose} SpinePose */
/** @typedef {import("../pet-pack.js").SpineAsset} SpineAsset */
/** @typedef {import("./spine.js").Player} Player */

const MIX_SECONDS = 0.25;
const MARGIN = 0.06;
const FIT_STEP_SECONDS = 1 / 30;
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

  const atlasText = await (await readAsset(asset.atlas)).text();
  const pageNames = atlasPages(atlasText);
  if (!pageNames.length) throw new Error(`No pages in ${asset.atlas.pathname}`);
  const uniquePages = [...new Set(pageNames)];
  const images = new Map(
    await Promise.all(uniquePages.map(async (name) => [name, await loadPage(name, asset.atlas)])),
  );
  const pma = /^\s*pma\s*:\s*true\s*$/m.test(atlasText);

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
    context = new spine.webgl.ManagedWebGLRenderingContext(canvas, {
      alpha: true,
      premultipliedAlpha: true,
      antialias: true,
    });
    if (!context.gl) throw new Error("No WebGL context");

    const atlas = new spine.TextureAtlas(atlasText, (name) => {
      const image = images.get(name);
      if (!image) throw new Error(`Missing loaded atlas page "${name}"`);
      const texture = new spine.webgl.GLTexture(context, image);
      textures.push(texture);
      return texture;
    });
    if (!atlas.pages.length) throw new Error(`No pages in ${asset.atlas.pathname}`);

    const skeletonData = new spine.SkeletonJson(
      new spine.AtlasAttachmentLoader(atlas),
    ).readSkeletonData(json);
    skeleton = new spine.Skeleton(skeletonData);
    const stateData = new spine.AnimationStateData(skeletonData);
    stateData.defaultMix = MIX_SECONDS;
    animationState = new spine.AnimationState(stateData);
    fit = measureFit(skeletonData, poses);
    renderer = new spine.webgl.SceneRenderer(canvas, context);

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
      // Preserve continuing lower tracks across transitions.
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
    skeleton.updateWorldTransform();

    const gl = context.gl;
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    renderer.begin();
    renderer.drawSkeleton(skeleton, pma);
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

function atlasPages(text) {
  let atPage = true;
  const pages = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line) {
      atPage = true;
    } else if (atPage && !line.includes(":")) {
      pages.push(line);
      atPage = false;
    }
  }
  return pages;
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
      if (!animation) throw new Error(`skeleton has no animation "${name}"`);
      return animation;
    });

    const skeleton = new spine.Skeleton(skeletonData);
    const probe = new spine.AnimationState(new spine.AnimationStateData(skeletonData));
    tracks.forEach((name, track) => probe.setAnimation(track, name, true));

    const duration = Math.max(...animations.map((animation) => animation.duration));
    const steps = Math.ceil(duration / FIT_STEP_SECONDS);
    for (let i = 0; i <= steps; i++) {
      const delta = i === 0 ? 0 : FIT_STEP_SECONDS;
      probe.update(delta);
      probe.apply(skeleton);
      skeleton.updateWorldTransform();
      skeleton.getBounds(offset, size);
      if (!(size.x > 0 && size.y > 0)) continue;
      minX = Math.min(minX, offset.x);
      minY = Math.min(minY, offset.y);
      maxX = Math.max(maxX, offset.x + size.x);
      maxY = Math.max(maxY, offset.y + size.y);
    }
  }

  if (!Number.isFinite(minX)) {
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
