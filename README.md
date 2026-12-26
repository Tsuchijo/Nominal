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
5. To test breakup, float just inside the side passage, a little before its orange band. Aim down at the band, select 4 and click. Look through the new seam as the gun pod drifts away. To try a temporary bond, repeat on a fresh ship and immediately press 3 and hold the mouse button on the same spot. Foam can catch sections still aligned within 60 cm and about 7 degrees. Keep filling the seam so it holds. The gap in the cable remains.

## Shipyard

Press **F2** or **B** at any time to open the shipyard and build your own ship. You start with a bridge, or with the last ship you flew.

1. Pick a part from the list with the mouse or the up and down arrows. Click a heading to open it, or press **/** and type to search by name, group, size or description.
2. Hull modules dock at mint rings. Orange and mint striped rings are wide cargo ports, which only fit each other. Equipment goes on hardpoints, marked by corner brackets on the hull. Small ones come in fours, medium in pairs on rooms and large singly. The part appears in place with a mint frame. An orange frame means it cannot go there, and the reason is shown at the bottom.
3. Click to place it. T rolls it about the port it docks with and R picks another of its ports, so any module can stand on end or lie on its side. Dock to a port on top of something to build upward. Right-click removes what is under the mouse. Z undoes.
4. Drag to orbit, use the wheel to zoom, and press V to slice the decks away and look inside.
5. Press Enter to fly it. You need a bridge, a reactor and an engine, all connected. The panel on the right lists how hard the ship can push and turn each way, and marks the ways it cannot move.

Press N to step through five example ships. The current ship is saved when you leave the yard, in `~/Library/Application Support/Nominal/ship.txt` on Mac and `~/.nominal-ship.txt` elsewhere. It is a short text file, so you can share it.

Every module has stats, shown on the right. Press G to give the ship and the whole parts list stats from a new production run. Each number shows how far it is from the factory value, green for better and orange for worse. F goes back to factory stats. The run is saved with the ship.

Ships can be up to 7 tiles wide, 7 high and 8 long, including equipment. A tile is 3.2 m. Every connection has a hatch, a sawable collar and a copper trunk. Loops of hallway keep the power on after a single cut. A gun aimed across your own ship will hit it.

Modules are plain data files. See [modules/README.md](modules/README.md) to add your own.

### Keeping it flying

These rules apply to ships from the yard. The stock ship flies as before.

- **Fuel** Engines, thrusters and evaporators share every connected tank. Reactors have their own supply, topped up from the tanks. Fuel has mass, so a full ship is slower. Losing a tank loses what was in it.
- **Engines** An engine pushes away from its nozzle, and can face any way. Anything that does not push through the center of mass also turns the ship, harder the farther out it is. The flight computer combines engines, thrusters and flywheels to do what you ask and cancels unwanted spin when it can. Point at an engine or thruster in the shipyard to see what it gives. Up to eight engines, with a breaker for each direction.
- **Thrusters** An RCS cluster pushes both ways along the surface it sits on. The bridge has flywheels that turn the ship slowly without fuel.
- **Heat** Reactors, engines, thrusters and guns heat up, and coolant carries heat to the radiators. Radiators glow and work better when hot. Anything above 120 °C shuts down until it cools to 95 °C. An evaporator burns fuel for extra cooling and starts switched off.
- **Toughness** Tough modules take shallower and narrower cuts. Armor slabs protect the hull below.
- **Power** Solar wings work only when they face the sun. Each kind of equipment has its own row on the breaker panel.

### Spin

You and loose objects float freely. When the ship turns, the hull moves around you, and it feels like being thrown outward. The suit jets can keep up with about 0.7 g. Past that you end up against the outer wall. The visor shows how hard the spin pulls where you are. Hold X near a surface to hang on, up to 3 g.

Indoors, a steady pull of 0.1 g or more becomes gravity. Your view turns until your feet point outward, WASD walks along whatever is now the floor, Space jumps and C crouches. Keep holding Space to add the jets. A long ship spinning end over end becomes two towers, with the bow and stern at the bottom, so close hatches to stop a fall and hold X with WASD to climb. To set it up, spin the ship from the helm, release the mouse and leave with F. The pull is stronger farther from the middle.

On yard ships a working bridge holds a fast spin on a steady axis, with a short RCS burst to line it up and then flywheels alone. Without power most ships flip over when spun nose over tail. With assist off (Z) the suit does not follow the ship at all, so your view stays fixed on the stars. A safety line stops you 32.5 m out.

Ships turn about their center of mass, which shifts as fuel burns and pieces come off. A lopsided ship tumbles.

### Air and foam

Holes in the hull let the air out, and pull you and anything loose toward them. The ship drifts and turns slightly the other way. Small ones take a minute to empty a room, larger ones seconds, and a large one can throw you out. Rooms joined by open hatches share their air, so close hatches with G to save the rest. Nothing refills the air yet.

Press 3 and hold the mouse button to spray foam. It sticks to the edge of a hole and swells into lumps that pile up over the gap and the wall around it. A patch stays until you cut it out. Work around the rim of a large hole, since there is nothing to catch foam in the middle. Any hole can be closed, but wide ones take far more foam. Escaping air drags the spray along, and foam that misses shrivels up. A full sprayer holds 120 globs. To refill it, take a foam canister from an airlock or storage room and click again.

Foam only keeps the air in. To rebuild what was there, press 5, stay within 2.5 m and hold the mouse button on the damage. The welder works inward from sound metal, replaces foam as it goes and brings back consoles and machinery, but not cut wiring. The hole from a fresh laser cutter takes about 30 seconds and half the plate in a full welder. Hull plates from small and large storage rooms refill it.

### Loose objects

Ammo boxes, supplies, crates and containers are real objects. With hands selected, click one to take it. Aim at a free slot of its size or larger and click to secure it there, or click elsewhere to let go. Loose objects drift when the ship accelerates.

Small storage has 18 small slots, medium storage 10 medium slots, and large storage 3 large and 15 small slots. Racks and lockers go outside. The loading bay has a wide outer door, and only cargo ports and the bay door are wide enough for containers.

Point defense starts switched off. Once on, it fires at range targets within 160 m by itself. When it runs dry, carry an ammo box to the room it is mounted on and click.

## Controls

| Input | Action |
| --- | --- |
| Mouse, arrows | Look, apply helm torque or aim gun |
| WASD, Space / C | Forward, left, back, right, up / down |
| Q / E | Roll |
| X | Brake, hold on, or climb with WASD in spin gravity. At the helm this requires a powered drive |
| Shift, Z | Faster suit movement, toggle suit stabilization |
| 1 / 2 / 3 / 4 / 5 | Hands / laser cutter / sealing foam / collar saw / welder |
| Left click | Touch, cut, saw or shoot. Hold to spray foam or weld |
| Wheel | Tool diameter, 20 cm to 1.7 m |
| Right click | Put tool away or leave a station |
| F | Use equipped action or release station |
| G / L | Toggle nearby inline hatch / suit lamp |
| V | Toggle leak vision, on by default |
| Tab / P | Toggle visor / save a capture to ~/Nominal-capture.png on Mac or capture.png elsewhere |
| Esc, F1 or Enter | Pause or resume |
| F2 or B | Open the shipyard |
| F5 / F6 | Reset this ship / switch between the two stock layouts |
| F9 | Debug: refill the foam sprayer and welder |
| F10 | Quit |

On a Mac keyboard you may need Fn with the function keys. The optional first command-line argument selects internal render width, default 800 on Mac and 1120 elsewhere. Try `cargo run --release --locked -- 800` for lower GPU cost.

## Prototype scope

The inventory is a fixed set of tools. Suits carry one object at a time. The railgun is a hitscan range exercise with stationary targets. No enemy AI, audio, atmosphere, multiplayer or save system. The suit has a 32.5 m safety line. Objects do not collide with each other or fit through a doorway narrower than they are. Detached pieces drift and spin, block the suit and cast shadows. They do not run independent electronics, fight, collide with each other or support further carving. The engine caps debris at 32 bodies and 64 MiB per reset. Tiny chips and excess pieces are discarded. Reset if stranded.

## Development

Add `--ship 0` to an offscreen render, or a path to a saved ship, to view a yard-built ship. Its views are yard, cutaway, helm, power, engine, rail, hull, hot, carry, foam, weld, leak, leak-behind, split, and a part number with an optional -aft.

Add `--part ENGINE` to the yard view to choose the part being placed.

Run `cargo test --locked --release -- --include-ignored` for simulation and GPU tests. Offscreen example: `cargo run --locked --release -- --render rail.png 1120 8 rail`. Views include spawn, helm, power, branch, rail, shot, split, cabin, stern, cut, hull and help. Append --clean to hide visor text while preserving physical screens. See ARCHITECTURE.md for implementation details.
