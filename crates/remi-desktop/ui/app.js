import { loadPetPack } from "./pet-pack.js";
import { mount } from "./renderer/spine.js";

/// `PetState`, serialised by serde as snake_case (remi-core `state.rs`). The order is the debug
/// cycle order, which is why it reads as a turn rather than alphabetically.
const STATES = [
  "idle",
  "thinking",
  "viewing",
  "writing",
  "replying",
  "waiting_for_input",
  "proud",
  "background",
  "offline",
];

const root = document.getElementById("root");
const label = document.getElementById("debug-label");
let state = "idle";
let hasApplied = false;
let pack;
let player;
let switchSeq = 0;
const tauri = window.__TAURI__;

async function boot() {
  const selection = await tauri?.core?.invoke("pet_selection");
  pack = await loadPetPack(selection);
  try {
    player = await mount(root, pack.asset, pack.poses);
  } catch (err) {
    throw new Error(`Pet "${pack.id}": ${err.message}`, { cause: err });
  }

  // Subscribe *before* asking for the current pose. The other order has a gap: a state change
  // landing between the two would be emitted to nobody and then not be in the answer either.
  let receivedState = false;
  let unlistenState;
  let unlistenSelect;
  try {
    unlistenState = await tauri?.event?.listen("pet://state", (event) => {
      receivedState = true;
      applyPayload(event.payload);
    });
    unlistenSelect = await tauri?.event?.listen("pet://select", (event) => {
      switchPet(event.payload);
    });
  } catch (err) {
    unlistenState?.();
    unlistenSelect?.();
    player.dispose();
    throw err;
  }

  // Then ask, because Tauri drops events that have no listener yet — the pet's first pose is
  // usually emitted while this page is still parsing, and a late reader must still be able to see
  // the current value.
  let first = null;
  try {
    first = await tauri?.core?.invoke("pet_state");
  } catch (err) {
    console.warn("could not read the current pet state:", err);
  }
  if (!receivedState) applyPayload(first ?? { state });

  window.addEventListener("pagehide", (event) => {
    if (event.persisted) return;
    unlistenState?.();
    unlistenSelect?.();
    player?.dispose();
  });
  window.addEventListener("keydown", onKeyDown);
  window.addEventListener("contextmenu", onContextMenu);
  window.addEventListener("mouseup", onContextMenuMouseUp);
  window.addEventListener("blur", cancelContextMenu);
  window.addEventListener("pointercancel", cancelContextMenu);
  // Handy from the webview inspector: `__remi.apply("proud")`, `__remi.setLive(false)`,
  // `__remi.switchPet("closure")`.
  window.__remi = { apply, setLive, switchPet, states: STATES, get state() { return state; } };
}

async function switchPet(requestedId) {
  if (typeof requestedId !== "string" || !requestedId) return;
  const seq = ++switchSeq;
  if (requestedId === pack?.id) return;

  const stage = document.createElement("div");
  stage.className = "pet-stage";
  root.appendChild(stage);
  let nextPlayer;
  try {
    const nextPack = await loadPetPack({ requested: requestedId });
    if (nextPack.id !== requestedId) {
      throw new Error(`Pet "${requestedId}" is missing from the bundle`);
    }
    if (seq !== switchSeq) return;

    nextPlayer = await mount(stage, nextPack.asset, nextPack.poses);
    if (seq !== switchSeq) {
      nextPlayer.dispose();
      return;
    }

    nextPlayer.play(nextPack.poseFor(state), { transition: false });
    for (const child of [...stage.children]) root.appendChild(child);
    const prevPlayer = player;
    pack = nextPack;
    player = nextPlayer;
    nextPlayer = null;
    prevPlayer?.dispose();

    tauri?.core?.invoke("set_pet", { id: nextPack.id }).catch((err) => {
      console.error("could not save selected pet:", err);
    });
  } catch (err) {
    nextPlayer?.dispose();
    if (seq === switchSeq) {
      console.error(err);
      show(`Pet "${requestedId}": ${err.message}`, 8000);
    }
  } finally {
    stage.remove();
  }
}

/// Everything one `pet://state` carries: the pose, and whether that pose is still being heard.
/// Rust decides both — this only draws them.
function applyPayload(payload, options) {
  if (!payload) return;
  setLive(payload.live !== false);
  apply(payload.state, options);
}

/// Grey and dim her while the shown session's connection is not delivering (see index.html). The
/// default is live, so a payload from a build that predates the field, or none at all, leaves her
/// in colour rather than accusing a healthy session of being stale.
function setLive(live) {
  document.body.dataset.live = live ? "true" : "false";
}

function apply(next, options) {
  state = typeof next === "string" && next ? next : "idle";
  // The window applies the grey `offline` treatment in index.html.
  document.body.dataset.state = state;
  const transition = options?.transition ?? hasApplied;
  hasApplied = true;
  player.play(pack.poseFor(state), { transition });
}

/// Right-clicking Remi opens the session menu. A webview cannot draw a native menu, so all this
/// does is forward the gesture — the menu itself is built in Rust, from the registry.
///
/// `preventDefault` is what stops the webview's own menu appearing over it. Listening on the
/// window rather than on #root matters: the renderer's canvas covers the whole page, and while
/// `pointer-events: none` keeps it out of the way of a drag, nothing should depend on that here.
///
/// The click's position goes along because Rust cannot find the cursor itself everywhere: Wayland
/// gives no app the global pointer position. `clientX`/`clientY` are logical pixels from the
/// window's top-left, which is what the menu is placed in.
let pendingContextMenu = null;

function onContextMenu(event) {
  event.preventDefault();
  const at = { x: event.clientX, y: event.clientY };

  // WebKitGTK emits contextmenu while the right button is still down. Opening the native
  // menu then lets that same button's release dismiss it, especially after a long press.
  // Wait for release instead. Backends that emit contextmenu on release, and keyboard
  // invocation, can open immediately because the right button is already up.
  pendingContextMenu = null;
  if (event.buttons & 2) {
    pendingContextMenu = at;
    return;
  }
  openContextMenu(at);
}

function onContextMenuMouseUp(event) {
  if (event.button !== 2 || !pendingContextMenu) return;
  const at = pendingContextMenu;
  pendingContextMenu = null;
  openContextMenu(at);
}

function cancelContextMenu() {
  pendingContextMenu = null;
}

function openContextMenu(at) {
  tauri?.core?.invoke("context_menu", at).catch((err) => {
    console.error("could not open the session menu:", err);
  });
}

/// Cmd on macOS, Ctrl everywhere else — the same modifier every app there zooms with.
const MAC = /Mac/.test(navigator.platform);

/// Digits pick a state directly, arrows step through them, so every pose can be reached without an
/// agent running. The window takes focus on click like any other.
///
/// Cmd/Ctrl `=` and `-` make her bigger and smaller. `+` and `_` too, which is the same key with
/// Shift held, so a slightly late finger on Shift still counts. Only the direction is sent: how
/// far a step goes, and where it stops, is Rust's.
function onKeyDown(event) {
  const modifier = MAC ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (modifier && !event.altKey) {
    const bigger = { "=": true, "+": true, "-": false, "_": false }[event.key];
    if (bigger === undefined) return;
    event.preventDefault();
    tauri?.core?.invoke("change_size", { bigger }).catch((err) => {
      console.error("could not resize the pet:", err);
    });
    return;
  }
  if (event.metaKey || event.ctrlKey || event.altKey) return;

  let next = null;
  const digit = Number.parseInt(event.key, 10);
  const current = Math.max(0, STATES.indexOf(state));
  if (digit >= 1 && digit <= STATES.length) {
    next = STATES[digit - 1];
  } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
    next = STATES[(current + 1) % STATES.length];
  } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
    next = STATES[(current + STATES.length - 1) % STATES.length];
  }
  if (!next) return;

  event.preventDefault();
  apply(next);
  show(next.replace(/_/g, " "));
}

/// A caption, not UI: the window is transparent and always on top, so anything permanent here is
/// something the user has to look at forever. It fades itself out.
///
/// Who Remi is showing is deliberately *not* here. It lives in the session menu, which has the
/// width for a machine name, a session name and an ssh failure reason side by side — none of which
/// fit on one line inside a 180 px window without either shrinking Remi or covering her.
let hideTimer = 0;
function show(text, ms = 1400) {
  label.textContent = text;
  label.classList.add("visible");
  clearTimeout(hideTimer);
  hideTimer = setTimeout(() => label.classList.remove("visible"), ms);
}

boot().catch((err) => {
  console.error(err);
  show(String(err), 30000);
});
