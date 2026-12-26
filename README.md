# Nominal 0.4.1  /  Flight and gunnery

Unzip and open Nominal.app on a Metal-capable Mac running macOS 12 or newer. Both Apple silicon and Intel code are included. The app uses an ad hoc signature without Apple notarization. If macOS blocks the download, you can build the source locally with Rust and Xcode Command Line Tools. From the folder containing Cargo.toml run `cargo run --locked --release`. With rustup installed, `bash packaging/macos.sh` builds a universal app.

Click once to capture the mouse. The small mint cross marks your aim. Get within 2.2 m to operate a surface. Select **1** before touching equipment. Tools can cut right through a console.

## Mac startup diagnostics

This build opens the window before initializing the renderer. On Mac the default is 800 × 450 with direct lighting and primary debris rays. To try full indirect lighting, run `./Nominal.app/Contents/MacOS/Nominal 1120 --full` from the directory containing the app. A pipeline compilation error triggers a retry with the alternate lighting path.

If startup fails, in Finder press Command-Shift-G, enter `~/Library/Logs`, and look for Nominal.log. The previous run is saved as Nominal-previous.log. No data is sent automatically. If neither log appeared for this launch, open the macOS crash report and look for Exception Type and Termination Reason. Mention your macOS version and whether the machine is Intel or Apple silicon.

## Try this first

1. Face the bridge window and tap W to move closer. Look down at the teal HELM screen. Click it or the orange grip on the right. Hold W for two seconds and let go. Try a small sideways mouse input. The stars keep turning after your hand stops. Countersteer or hold X to arrest both translation and spin. Press F to float free.
2. Press F5 for a fresh ship with the range targets alongside. From spawn, hold S about 1.3 seconds to back through the first collar. Facing the bow, POWER sits on the left. Click a circuit row to switch it. MAIN DRIVE frees 5 MW. The large orange lever opens or resets the main breaker. Main power loss leaves battery-backed lights running until their packs drain.
3. Turn toward the opposite wall. Follow the luminous stripe through the T to the gun. Look down below the window and click the gun display or grip. Mouse to aim, left-click to fire. Five stationary targets are visible off starboard. Each hit removes one. The ship recoils. F releases the gun.
4. A shot adds 16 MW for 0.65 seconds. Reload takes 1.8 seconds. On the standard 10 MW baseline the batteries must cover the whole spike. Try firing repeatedly with the main drive enabled, then repeat with it off. A shortfall lasting 0.35 seconds trips the breaker. Shed load and flip the grip at POWER. F6 swaps in an additional battery bay and resets the range.
5. To test breakup, float just inside the side passage, a little before its orange band. Aim down at the band, select 4 and click. Look through the new seam as the gun pod drifts away. To try a temporary bond, repeat on a fresh ship and immediately press 3 and click at the same spot. The mint seal can catch sections still aligned within 60 cm and about 7 degrees. The seal lasts 45 simulation seconds. The gap in the cable remains.

## Shipyard

Press **F2** or **B** at any time to open the shipyard and build your own ship. You start with a bridge, or with the last ship you flew.

1. Pick a part from the list with the mouse or the up and down arrows.
2. Point at a side of the ship that has a mint docking ring. The part appears in place with a mint frame. An orange frame means it cannot go there, and the reason is shown at the bottom.
3. Click to place it. R turns it to the next way it fits. Right-click removes the part under the mouse. Z undoes.
4. Drag to orbit, use the wheel to zoom, and press V to slice the decks away and look inside.
5. Press Enter to fly it. You need a bridge, a reactor and an engine, all connected.

Press N to step through three example ships. The current ship is saved when you leave the yard, in `~/Library/Application Support/Nominal/ship.txt` on Mac and `~/.nominal-ship.txt` elsewhere. It is a short text file, so you can share it.

| Part | Purpose |
| --- | --- |
| Bridge | Helm. One per ship, always facing forward |
| Reactor | 10 MW and a breaker panel. Up to three |
| Engine | Thrust. Draws 5 MW, or 8 with overdrive. Up to four |
| Battery | 180 MJ of reserve |
| Railgun | 16 MW for each shot. Needs open space ahead. Up to four |
| Hallway, Gallery | Straight connectors, one and two tiles long. The gallery has windows |
| Corner, Tee, Cross | Connectors for turns and junctions on one deck |
| Shaft, Lift, Hub | Connectors between decks. The hub has ports on all six sides |
| Hold | Two by two cargo bay with eight ports |
| Cupola | Glass observation room |
| Airlock | Outer hatch for getting outside without cutting a hole |
| Truss | Open frame. Carries structure and power, not crew |

Ships can be up to 7 tiles wide, 3 decks high and 8 tiles long. A tile is 3.2 m. Heavier and longer ships accelerate and turn more slowly, and losing a section makes what is left more nimble. Every connection has a hatch, a sawable collar and a copper trunk. Loops of hallway keep the power on after a single cut. A gun aimed across your own ship will hit it.

## Controls

| Input | Action |
| --- | --- |
| Mouse, arrows | Look, apply helm torque or aim gun |
| WASD, Space / C | Forward, left, back, right, up / down |
| Q / E | Roll |
| X | Brake. At the helm this requires a powered drive |
| Shift, Z | Faster suit movement, toggle suit stabilization |
| 1 / 2 / 3 / 4 | Hands / laser cutter / sealing foam / collar saw |
| Left click | Touch, cut, spray, saw or shoot |
| Wheel | Tool diameter, 20 cm to 1.7 m |
| Right click | Put tool away or leave a station |
| F | Use equipped action or release station |
| G / L | Toggle nearby inline hatch / suit lamp |
| Tab / P | Toggle visor / save a capture to ~/Nominal-capture.png on Mac or capture.png elsewhere |
| Esc, F1 or Enter | Pause or resume |
| F2 or B | Open the shipyard |
| F5 / F6 | Reset this ship / switch between the two stock layouts |
| F10 | Quit |

On a Mac keyboard you may need Fn with the function keys. The optional first command-line argument selects internal render width, default 800 on Mac and 1120 elsewhere. Try `cargo run --release --locked -- 800` for lower GPU cost.

## Prototype scope

The inventory is a fixed set of tools. There is no cargo inventory or consumable stock yet. The railgun is a hitscan range exercise with stationary targets. No enemy AI, audio, atmosphere, multiplayer or save system. The suit stays in the bridge reference frame with a 32.5 m safety radius. Detached pieces drift and spin, block the suit and cast shadows. They do not run independent electronics, fight, collide with each other or support further carving. The engine caps debris at 32 bodies and 64 MiB per reset. Tiny chips and excess pieces are discarded. Reset if stranded.

## Development

Add `--ship 0` to an offscreen render, or a path to a saved ship, to view a yard-built ship. Its views are yard, cutaway, helm, power, engine, rail, hull, split, and a part number with an optional -aft.

Run `cargo test --locked --release -- --include-ignored` for simulation and GPU tests. Offscreen example: `cargo run --locked --release -- --render rail.png 1120 8 rail`. Views include spawn, helm, power, branch, rail, shot, split, cabin, stern, cut, hull and help. Append --clean to hide visor text while preserving physical screens. See ARCHITECTURE.md for implementation details.
