/** @typedef {{tracks: readonly string[]}} SpinePose */
/** @typedef {{runtimeVersion: string, skeleton: URL, atlas: URL}} SpineAsset */

export async function loadPetPack({ requested, fallback } = {}) {
  const indexUrl = new URL("assets/pets/index.json", import.meta.url);
  const { pets } = await readJson(indexUrl);
  if (!Array.isArray(pets) || !pets.length) {
    throw new Error("Pet catalog is empty");
  }

  // The standalone browser preview uses the first pack when there is no desktop configuration.
  const id = pets.includes(requested) ? requested : (fallback ?? pets[0]);
  if (!pets.includes(id)) throw new Error(`Default pet "${id}" is missing from the bundle`);
  if (requested != null && id !== requested) {
    console.warn(`Pet "${requested}" is missing from the bundle. Using "${id}".`);
  }

  const manifestUrl = new URL(`${encodeURIComponent(id)}/pet.json`, indexUrl);
  const { spine, statePoses } = await readJson(manifestUrl);
  if (!spine || typeof spine.runtimeVersion !== "string" || !spine.poses || !statePoses) {
    throw new Error(`Pet "${id}" has an invalid manifest`);
  }

  const byState = new Map();
  const byTracks = new Map();
  for (const [state, poseId] of Object.entries(statePoses)) {
    const tracks = Object.hasOwn(spine.poses, poseId) ? spine.poses[poseId]?.tracks : null;
    if (!Array.isArray(tracks) || !tracks.length ||
        tracks.some((name) => typeof name !== "string" || !name)) {
      throw new Error(`Pet "${id}" has an invalid pose "${poseId}" for state "${state}"`);
    }
    const key = JSON.stringify(tracks);
    if (!byTracks.has(key)) byTracks.set(key, { tracks });
    byState.set(state, byTracks.get(key));
  }
  const idle = byState.get("idle");
  if (!idle) throw new Error(`Pet "${id}" has no idle pose`);

  /** @type {SpineAsset} */
  const asset = {
    runtimeVersion: spine.runtimeVersion,
    skeleton: assetUrl(spine.skeleton, manifestUrl),
    atlas: assetUrl(spine.atlas, manifestUrl),
  };
  return { id, asset, poses: [...byTracks.values()], poseFor: (state) => byState.get(state) ?? idle };
}

export function assetUrl(path, baseUrl) {
  if (typeof path !== "string" || /[\\:?#%]/.test(path) ||
      path.split("/").some((part) => !part || part === "." || part === "..")) {
    throw new Error(`Invalid asset path "${path}" in ${baseUrl.pathname}`);
  }
  return new URL(path.split("/").map(encodeURIComponent).join("/"), baseUrl);
}

export async function readAsset(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Could not load ${url.pathname} (HTTP ${response.status})`);
  return response;
}

export async function readJson(url) {
  const response = await readAsset(url);
  try {
    return await response.json();
  } catch (err) {
    throw new Error(`Invalid JSON in ${url.pathname}: ${err.message}`, { cause: err });
  }
}
