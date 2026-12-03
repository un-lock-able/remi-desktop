/** @typedef {import("../pet-pack.js").SpinePose} SpinePose */
/** @typedef {import("../pet-pack.js").SpineAsset} SpineAsset */
/** @typedef {{play(pose: SpinePose, options: {transition: boolean}): void, dispose(): void}} Player */
/** @typedef {{mount(root: HTMLElement, asset: SpineAsset, poses: readonly SpinePose[]): Promise<Player>}} SpineBackend */

/** @type {Map<string, () => Promise<SpineBackend>>} */
const backends = new Map([
  ["3.8", () => import("./spine-3.8.js")],
  ["4.2", () => import("./spine-4.2.js")],
]);

/**
 * @param {HTMLElement} root
 * @param {SpineAsset} asset
 * @param {readonly SpinePose[]} poses
 * @returns {Promise<Player>}
 */
export async function mount(root, asset, poses) {
  const loadBackend = backends.get(asset.runtimeVersion);
  if (!loadBackend) throw new Error(`Unsupported Spine runtime "${asset.runtimeVersion}"`);
  const backend = await loadBackend();
  return backend.mount(root, asset, poses);
}
