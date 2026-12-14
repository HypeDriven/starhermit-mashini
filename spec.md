# Mashini — running spec

Mashini is a die-cast toy car sandbox on a maple tabletop, built in Rust for the StarHermit engine
(1.62.0, WebGPU in browsers). Published on StarHermit as uploaded game `8d693360-e3f1-48f3-91e8-638834104c34`.

## Play

- The tabletop starts with a starter circuit and one red Sprint GT. Cars start at rest; red roller
  boosters (drums, eight speeds from 2 to 40 m/s) and conveyor lifts keep them moving.
- Tapping a car opens its model workshop: drag to turn it, **Take apart** spreads the body shell,
  glazing, seats and wheel assemblies with labelled callouts. During play, dragging a car nudges it,
  with a soft limit on fast swipes.
- **Garage**: pick a model, then a paint, then **Go** to place it at the start. A fleet holds up to 100
  cars; adding to a full fleet replaces the oldest.
- **Tracks**: pick a piece and its facing, tap the tabletop to place it. Matching connectors join at
  the same height. Tapping a placed piece replaces or removes it; boosters take **− Speed / + Speed**.
  The green switching junction has a brass lever that alternates routes after each car, or on tap.
- **Tracks → Mats** offers grass, sand and rinse straightaways in four facings. Grass slows the wheels,
  while sand has less sideways grip. A rinse (pit) mat is wet blue: it sprays the car with a burst of
  droplets and lets it roll on with little resistance. All snap to connectors and are saved with the track.
- **Tracks → Stunts** offers three arches over a straight, each in four facings. A **hoop** kicks a car on
  through it, straightens it into the lane and throws every junction onto its second path (a hidden
  line: the jump route). A **flame** arch singes the moment with a burst of fire and a small push, and
  the car keeps going. A **photo** arch flashes the screen white as a car passes. Each pass shows a
  toast with the car's running count ("Hoop! ×3"); missing an arch changes nothing. Cars count passes
  across teleports back to the start.
- **Garage** holds six models in two rows: Sprint GT, Vista Wagon, Orchard Pickup, and the Spoke Bike
  (a motorbike on training wheels), the Trail ATV (knobbly tyres that roll over
  grass and sand with little loss) and the Hen Hauler (a chicken-shaped truck that drags through grass and sand). Beneath them are
  clip-on **Spoiler** (downforce that grows with speed and more grip), **Big wheels** (taller wheels
  that lift the body and lose less speed on grass and sand), **Rider** (a small friend who waves while
  the car is airborne) and **Decal** (cycles hood stickers: stripes, star, checks, flames; shown over the
  paint and saved with the car). Parts and stickers are chosen before **Go** and kept with each car.
- **Menu → Share table** copies a text code of the whole layout (pieces, anchors, buckets, launch
  boost) to the clipboard; **Open shared** reads a code from the clipboard (asking for clipboard
  permission) and replaces the layout with it, or says "No table code on the clipboard".
- **Water bucket**: three glass bucket depths. Cars sink with bubbles; water resistance slows each
  submerged wheel.
- Cars teleport back to the start after three seconds in water, after settling off the road, or after
  60 s of simulation standing still. Departure and arrival are marked by amber and teal particle
  bursts that the scene can hide.
- **Menu**: a small ⋯ button at the top right of the play screen opens the menu when held for
  0.65 s (a green ring fills around it while held); a short tap, or sliding off before the ring
  completes, does nothing. Escape opens and closes it at once. The menu holds the settings that are
  not play: **Toddler**, manual **Camera** (with **Zoom in / Zoom out** while on), **Music**,
  **Reset track**, **Settings** (the engine's Options) and **Quit**. The pause button stays on the
  play screen beside it.
- Dialogs (the menu and the track picker) have no close button: they dim the tabletop, and a tap
  beside the card closes them (the picker back to the menu, the menu back to play); a tap on the
  card that hits no button does nothing. Escape closes them the same way.
- **Menu → Reset track** opens a grid of nine pictured courses: Pocket Oval, Splash Jump,
  Switchback Run, then the stunt courses Ribbon Leap, Waterfall Bend, Canyon Hop, High Dive,
  Comet Run and Cloud Cascade, which grow from 17 to 32 pieces and end in long drops into water.
  Choosing one starts it with one red Sprint GT; closing the picker keeps the current layout and
  cars.
- **Toddler** (menu) hides the Tracks and Garage buttons; remembered between sessions. Layout and
  fleet are saved locally.
- After 15 s idle the camera follows a car with framing chosen by its motion (fast, falling, sinking)
  and hides the controls and mouse cursor; any input brings them back. Manual orbit and zoom can be enabled in the menu.

## Simulation

- Rapier at 120 Hz (two substeps per 60 Hz fixed step). Each car is a compound body (chassis box, the
  tuned cabin block and a massless roof cap matching each model's roof and rails) with four wheels on
  axle joints. Cars are drawn interpolated between fixed steps using the engine's render
  interpolation, and the follow camera tracks the same interpolated pose.
- Starter courses are tuned so every model completes them; `tests/vehicle.rs` checks laps, splashes,
  fork routing and launch speeds for all three models.

## Rendering

- Quality follows the engine's graphics level: four car mesh sets, tiered road tessellation, sky
  (SkyAtmosphere) and VolumetricClouds, and cascaded sun shadows that follow the view.
- Bucket water uses the engine's `WaterMaterial` (refraction through scene colour/depth, absorption,
  Fresnel reflection) where screen effects are available, over a baked Alembic wave surface with
  impact-placed waves; lower levels use a translucent surface.
- Tone mapping is Khronos PBR Neutral at exposure 0.92 with a light S-curve grade and vignette.
- At the two lowest graphics levels (quantum and atomic), chosen when the studio is built, Mashini
  renders lite: built-in standard materials instead of clear-coated physical paint, glass, basins and
  drops, no shader-material rims, no environment lighting (a brighter hemisphere light and metalness
  0 instead), no sky dome or clouds (the plain background shows), no grade or
  anti-aliasing pass, and no `WaterMaterial`; each bucket has an opaque basin under one tinted 42 %
  translucent water surface without the side layer, portals emit no sparkle particles, and the fixed track parts are merged into one
  mesh per material whenever the track is built. Dev builds read a `dev` launch parameter of
  `~`-separated tokens (`lite`, `unlit`, `noenv`, `nosky`, `noclouds`, `nograde`, `noaa`, `nopaint`,
  `noglass`, `norim`, `nowaterfx`, `nowater`, `nobuckets`, `nomerge`) that switch rendering features
  off (and `sparkle`, which keeps portal sparkles in lite) for GPU-cost A/B measurements; `simhash` logs a hash of the cars' poses each simulated second
  to show two builds step identical physics.

## Platform

- `starhermit.txt` declares name, description, owner, cover, banner, tags and release notes;
  `favicon.png` is the page icon. Build with `sh tools/build.sh`; publish with
  `tools/upload-game.mjs mashini` from the games folder.

## Tests

- `cargo test --release --offline`: simulation and route tests.
- Engine render checks with play scripts: `starhermit . --render-check --guest --script tests/<name>.play`
  for `workshop`, `route`, `camera`, `starters`, `toddler`, `menu`, `mats` and `stunts` (phone-sized: the ⋯ hold,
  short tap, dialog backdrops and Escape).

## Known gaps

- Shadows at the bucket floor are not verified on a GPU (headless checks run on a software renderer).
- No game-side Sound, Language or frame-rate options beyond the menu's Music toggle and what the
  engine's own Options (menu → Settings) provides.

Browser rendering uses the engine's asynchronous pipeline creation so newly encountered materials do not stall the page. Native play retains the engine's synchronous pipeline behavior.

On engine 1.53.0 and later, browser play through WebGL 2 compiles a frame's shader programs together and holds that frame until they are linked, blends skinned meshes in one pass, reuses the window pass's depth, and uses a hardware WebGL 2 context when WebGPU's adapter is software.

Engine 1.56.0 (host API minor 56) provides Auto and Custom graphics modes in Options. Auto uses the engine's device calibration and keeps its untimed resolution scale steady through hitches it cannot fix.

Engine 1.57.0 (host API minor 57): the bucket water refracts only where `renderer.capabilities.sceneColor` is true; otherwise it uses the translucent surface.

Engine 1.58.0 (host API minor 58): the sun casts contact-hardening shadows (`shadow.penumbra`, 0.8° disc, 0.75 m max radius) from graphics level 4 up, staying crisp at wheel and support contact while softening under elevated tracks and airborne cars; lower levels and lite keep the plain shadow filter.

The three newer models drive on the same tuned bodies as the first three (bike as the Sprint GT, ATV as the Orchard Pickup, hen as the Vista Wagon), so every starter course is completed by all six; they differ in how they take loose surfaces.

Engine 1.62.0 (host API minor 62) is the pinned engine; the 1.58.0 shadow behaviour above is unchanged.
