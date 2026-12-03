# Pet asset packs and display design

The desktop app uses Remi's Spine 4.2 export. Asset packs declare their runtime files and state-to-pose mapping. The webview uses the selected pack's Spine version to choose a player.

## Planned asset hierarchy

```text
assets/
  README.md
  preview/                         # GIFs for the repository README
  pets/
    index.json                     # default pet ID and available pet IDs
    remi/
      pet.json
      spine/
        skeleton.json              # move and rename Q蕾米.json
        leimi.atlas
        leimi.png
      source/
        Q蕾米.spine
        images/
```

Each pack has a stable ID. The index lists the bundled packs, for example `{ "pets": ["remi"] }`. Each ID resolves to `<id>/pet.json`. Paths in `pet.json` resolve relative to that manifest and stay within the pack. Preserve atlas page filenames and their paths relative to the atlas when staging the export.

`build.rs` stages the index, pack manifests, and declared skeletons, atlases and referenced pages into `crates/remi-desktop/ui/assets/pets/`. Keep `source/` and `preview/` in the repository. Track the source packs and generated directory with Cargo, and remove stale output when an asset moves or is removed. Record attribution and distribution terms per pack in `assets/README.md` and keep runtime notices with their vendor files. [Current staging code](../crates/remi-desktop/build.rs) · [Asset attribution](../assets/README.md)

## Pack manifest

The `spine` section declares `runtimeVersion`, `skeleton`, `atlas` and `poses`. `runtimeVersion` is a required major.minor string. Remi declares `"4.2"` and the second pack declares `"3.8"`. The app pins a runtime build for each supported version. The `statePoses` map connects serialized `PetState` values to pose IDs within the pack and must map `idle` to a valid pose. A pose lists its looping Spine animations in `tracks` in order, starting at track 0. `background` layers `light` over `a` and keeps track 0 running across the transition from `idle`.

| State | Pose ID | Remi Spine tracks |
| --- | --- | --- |
| `idle`, `offline` | `rest` | `a` |
| `viewing` | `read` | `a_win` |
| `thinking` | `think` | `b` |
| `writing`, `replying` | `write` | `d` |
| `waiting_for_input` | `wait` | `e` |
| `proud` | `proud` | `c` |
| `background` | `background` | `a`, `light` |

## Display responsibilities

Rust publishes `PetState` and liveness through `pet://state`. The webview owns the current payload and applies offline and disconnected styling. It resolves `state → pose ID → Spine tracks` and uses the pack's idle pose for an unmapped state. A repeated pose keeps playing. A manifest that names a missing file or animation fails validation. Report load errors in the existing display status area. [State enum](../crates/remi-core/src/state.rs) · [Current display controller](../crates/remi-desktop/ui/app.js)

The desktop configuration defines `pet = "remi"` as the default. Rust sends the configured ID and the default to the webview, which uses the default and logs a diagnostic when the configured ID is missing from the bundle. In a standalone browser preview, use the first listed pack. The obsolete `renderer` setting is accepted on read and omitted on save.

### Player interface

The contract lives in the webview as JavaScript described with JSDoc. The following TypeScript notation specifies its types.

```ts
type SpinePose = { tracks: readonly string[] };

interface Player {
  play(pose: SpinePose, options: { transition: boolean }): void;
  dispose(): void;
}

interface SpineBackend {
  mount(root: HTMLElement, asset: SpineAsset, poses: readonly SpinePose[]): Promise<Player>;
}
```

`SpineAsset` contains the resolved asset URLs and runtime version. `poses` lists the distinct reachable poses, including the idle fallback, for validation and stable framing. `mount` owns the canvas and releases partially acquired resources on failure. The first pose uses `transition: false`. `dispose` stops the frame loop, removes listeners and the canvas, and releases textures and WebGL resources.

The Spine entry point selects a version-specific adapter at mount. Each adapter owns its runtime namespace and validates the export's major and minor version before constructing the skeleton. Sample the union of reachable poses on a separate skeleton for fixed framing across state changes. The 4.2 adapter steps physics during both bounds sampling and playback. Both adapters preserve continuing lower tracks and composite into the transparent desktop window. [Spine 4.2 player](../crates/remi-desktop/ui/renderer/spine.js)

## Migration and verification

1. Migrate Remi to the asset pack. Update staging, viewer and exporter defaults, and asset documentation. Resolve state in the display controller, route `runtimeVersion` to the 4.2 adapter, and make each player own its resources. Verify every state, `idle ↔ background` blending and track continuity, offline styling, stable framing, and startup with an existing config. Check that missing assets and runtime mismatches produce clear diagnostics. Run the web and native viewers and the exporter against the new paths.
2. Add the pinned Spine 3.8 runtime, its adapter and the second pack. Start the app with each pack selected in `pet` and verify that both render through their declared versions. Check a mismatched declaration and verify that the error identifies the pack, declared version and export version.
3. Add a pet selection menu for switching without restarting. Keep the current player visible while mounting the new one in a hidden container. Apply the latest state to the new player with `transition: false`, swap the canvases, dispose the previous player, and persist the new pet ID. Keep the previous player if loading fails. Commit only the latest selection to the display when requests overlap and dispose superseded players. Verify `4.2 → 3.8 → 4.2`, failed loads, and state events received during a switch.
