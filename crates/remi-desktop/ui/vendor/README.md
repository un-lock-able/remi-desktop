# Vendored runtime

There is no build step, so third-party JS is committed here rather than installed.

| file | what | provenance |
|---|---|---|
| `spine-webgl.js` | Esoteric Software's official Spine WebGL IIFE build with an ES module export for `spine` | `@esotericsoftware/spine-webgl@4.2.120`, `dist/iife/spine-webgl.min.js`, fetched from unpkg 2026-09-14 |
| `spine-webgl-3.8.js` | Esoteric Software's official Spine 3.8 WebGL build with an ES module export for `spine` | `EsotericSoftware/spine-runtimes` commit `8b4844bd4b193ba9e54487ed397a777993cbad56` (`3.8` branch), `spine-ts/build/spine-webgl.js`, fetched 2026-12-03 |

`sha256(spine-webgl.js) = dfab49d58ff01b7ba4cf037ecb5f1385a4d8306649e1ea452817cac4d1b7fcae`
`sha256(spine-webgl-3.8.js) = e394bb4b22330333c5c74e768f81429016cffb70c6fb04cb8f0c5aeb21e5117f`

The 4.2 adapter uses `spine-webgl.js` for exports from Spine 4.2.x (Remi was exported from
Spine 4.2.43 and uses physics constraints). The 3.8 adapter uses `spine-webgl-3.8.js` for exports
from Spine 3.8.x. Each module export keeps its runtime namespace local to its adapter.

To update:

```sh
curl -sSL -o crates/remi-desktop/ui/vendor/spine-webgl.js \
  https://unpkg.com/@esotericsoftware/spine-webgl@4.2.120/dist/iife/spine-webgl.min.js
printf 'export { spine };\n' >> crates/remi-desktop/ui/vendor/spine-webgl.js

curl -sSL -o crates/remi-desktop/ui/vendor/spine-webgl-3.8.js \
  https://raw.githubusercontent.com/EsotericSoftware/spine-runtimes/8b4844bd4b193ba9e54487ed397a777993cbad56/spine-ts/build/spine-webgl.js
printf '\nexport { spine };\n' >> crates/remi-desktop/ui/vendor/spine-webgl-3.8.js
```
