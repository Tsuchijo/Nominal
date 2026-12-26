# Nominal 0.4.1  /  Flight and gunnery

Unzip and open Nominal.app on a Metal-capable Mac running macOS 12 or newer. Both Apple silicon and Intel code are included. The app uses an ad hoc signature without Apple notarization. If macOS blocks the download, you can build the source locally with Rust and Xcode Command Line Tools. From the folder containing Cargo.toml run `cargo run --locked --release`. With rustup installed, `bash packaging/macos.sh` builds a universal app, and `bash packaging/macos.sh aarch64` a quicker one for Apple silicon only.

Click once to capture the mouse. The small mint cross marks your aim. Get within 2.2 m to operate a surface. Select **1** before touching equipment. Tools can cut right through a console.

## Mac startup diagnostics

This build opens the window before initializing the renderer. On Mac the default is 800 × 450 with direct lighting and primary debris rays. To try full indirect lighting, run `./Nominal.app/Contents/MacOS/Nominal 1120 --full` from the directory containing the app. A pipeline compilation error triggers a retry with the alternate lighting path.

If startup fails, in Finder press Command-Shift-G, enter `~/Library/Logs`, and look for Nominal.log. The previous run is saved as Nominal-previous.log. No data is sent automatically. If neither log appeared for this launch, open the macOS crash report and look for Exception Type and Termination Reason. Mention your macOS version and whether the machine is Intel or Apple silicon.

## Try this first

You start on the command deck of a gunship, with a raider holding still about 100 m ahead and a little to the right. It has power, lights, guns and an airlock, but nobody aboard, so it never shoots back. F5 brings both ships back as new.

1. **Fly.** Click the captain's chair in front of you to take the helm. Point with the mouse and the ship turns to face the mint ring, then stops. WASD, Space and C push it, and it keeps drifting until you push back. Center the raider and press T to lock on. Now X matches its speed, H keeps the nose on it, and orange brackets or an arrow at the edge show where it is. F lets go. See [Flying](#flying).
2. **Torpedo, for light hulls.** Go aft past the bunks and through the port hatch, up the lift and forward to the TORPEDO ROOM above the crew quarters. Hatches start shut, so press G at each one. Click the screen, then click again to launch. The view switches to the camera in the nose. Steer with the mouse. It is live after 0.7 seconds. Its fuse sets it off about 3 m from a hull, or you can click. The shrapnel makes many small holes across several rooms, but armor stops it. The raider's point defense turret is on top and will shoot down what it can see, so come in from below. Right-click lets the torpedo fly on alone.
3. **Railgun, for armor.** It is to the right of the two hubs behind the command deck, so turn that side toward the raider first. A slug flies at 600 m/s and drills one narrow hole through about four walls. Nothing shoots it down. Each shot adds a 16 MW spike for 0.65 seconds. If the batteries cannot cover it the breaker trips. Reset it with the large orange lever in a reactor room.
4. **Chain gun, for whatever is outside.** Left of the hubs. Hold the button. It strips equipment off the hull, shoots down torpedoes and only just gets through a plain wall.
5. **Beam cutter, for close work.** Left of the torpedo room. Hold the button and sweep. It cuts sections off a ship, but reaches only 30 m, draws 22 MW and heats up fast. The gunship can run it for about 20 seconds before the breaker trips.
6. **Board.** Fly to within 20 m or so, lock on and hold X. Put on a suit at the white locker behind the helm, on the port side, or in the airlock, then leave through the airlock on the port side of the command deck. Your suit's safety line clips to whichever ship is nearer, and the bottom left shows which one that is. The raider's airlock is on its starboard side behind the command deck. Point at it and press G, or cut your own way in with the laser. Everything aboard works for you, including the helm, once you take the suit off at a locker. Until you take the helm its autopilot keeps it in place.
7. **Break it.** At a gun, the top left shows whether the raider still has power, drive and helm. Without them it drifts wherever it is pushed.

To test breakup by hand, select 4 and click an orange collar between two rooms. To stick it back on, press 3 straight away and hold the mouse button on the same spot. Foam can catch sections still aligned within 60 cm and about 7 degrees. Keep filling the seam so it holds. The gap in the cable remains.

F6 swaps to the original hand-built ship and its variant with an extra battery bay. That ship has a railgun but no torpedoes.

## Shipyard

Press **F2** or **B** at any time to open the shipyard and build your own ship. You start with a command deck, or with the last ship you flew.

1. Pick a part from the list with the mouse or the up and down arrows. Click a heading to open it, or press **/** and type to search by name, group, size or description.
2. Hull modules dock at mint rings. Orange and mint striped rings are wide cargo ports, which only fit each other. Equipment goes on hardpoints, marked by corner brackets on the hull. Small ones come in fours, medium in pairs on rooms and large singly. The part appears in place with a mint frame. An orange frame means it cannot go there, and the reason is shown at the bottom.
3. Click to place it. T rolls it about the port it docks with and R picks another of its ports, so any module can stand on end or lie on its side. Dock to a port on top of something to build upward. Right-click removes what is under the mouse. Z undoes.
4. Drag to orbit, use the wheel to zoom, and press V to slice the decks away and look inside.
5. Press Enter to fly it. You need a command deck, a reactor and an engine, all connected. The panel on the right lists how hard the ship can push and turn each way, and marks the ways it cannot move.

Press N to step through six example ships. The current ship is saved when you leave the yard, in `~/Library/Application Support/Nominal/ship.txt` on Mac and `~/.nominal-ship.txt` elsewhere. It is a short text file, so you can share it.

Every module has stats, shown on the right. Press G to give the ship and the whole parts list stats from a new production run. Each number shows how far it is from the factory value, green for better and orange for worse. F goes back to factory stats. The run is saved with the ship.

Ships can be up to 7 tiles wide, 7 high and 8 long, including equipment. A tile is 3.2 m. Every connection has a hatch, a sawable collar and a copper trunk. Loops of hallway keep the power on after a single cut. A gun aimed across your own ship will hit it.

Modules are plain data files. See [modules/README.md](modules/README.md) to add your own.

### Dueling a friend

Two people on the same Wi-Fi or Ethernet network can each build a ship and fight, one against one. Both need the same build of the game and the same kind of Mac, so the easiest way is to build the app once and give your friend a copy.

1. Both open the shipyard with F2. One presses **H** to host, the other **J** to join. The guest finds the host by itself. If that fails, type the address shown on the host's screen and press Enter. The same key again gives up.
2. Build. You stay connected while you both work. Press Enter when you are ready, and the fight starts once you both are. Changing your ship cancels ready.
3. You start on foot on your command decks, 240 m apart and facing each other. Everything works as it does alone, including boarding.
4. A ship that can neither fly nor shoot for 10 seconds has lost. That leaves time to run to a tripped breaker. A gun with nothing left to fire does not count. Blacking out for lack of air also loses, so watch your suit and your life support.
5. Press F2 to go back to the shipyard for a rematch. During the fight it takes two presses, and it brings your friend back too.

The fight does not pause. Escape frees the mouse while your ship coasts on.

The first time, macOS may ask whether Nominal may find devices on your local network and accept incoming connections. Allow both, or change it later in System Settings under Privacy & Security, Local Network, and under Network, Firewall. Guest networks often keep computers apart. Nothing goes beyond your own network: only the two ship designs and the controls are sent, on TCP port 47610, and the host announces itself on UDP port 47611.

`--host` or `--join [ADDRESS]` opens the shipyard already doing that, and `--ready` flies the last ship as soon as the other side is there.

### Keeping it flying

These rules apply to ships from the yard. The stock ship flies as before.

- **Fuel** Engines, thrusters and evaporators share every connected tank. Reactors have their own supply, topped up from the tanks. Fuel has mass, so a full ship is slower. Losing a tank loses what was in it.
- **Engines** An engine pushes away from its nozzle, and can face any way. Anything that does not push through the center of mass also turns the ship, harder the farther out it is. The flight computer combines engines, thrusters and flywheels to do what you ask and cancels unwanted spin when it can. Point at an engine or thruster in the shipyard to see what it gives. Up to eight engines, with a breaker for each direction.
- **Thrusters** An RCS cluster pushes both ways along the surface it sits on. The helm has flywheels that turn the ship slowly without fuel.
- **Heat** Reactors, engines, thrusters and guns heat up, and coolant carries heat to the radiators. Radiators glow and work better when hot. Anything above 120 °C shuts down until it cools to 95 °C. An evaporator burns fuel for extra cooling and starts switched off.
- **Toughness** Tough modules take shallower and narrower cuts. Armor slabs protect the hull below.
- **Power** Solar wings work only when they face the sun. Each kind of equipment has its own row on the breaker panel.

### Flying

The flight computer does the countersteering. It turns the ship to where you point and brakes in time to stop there, using whatever engines, thrusters and flywheels are left, so heavy or damaged ships take longer. Movement is still yours: let go of W and the ship coasts.

| At the helm | |
| --- | --- |
| Mint ring | Where the nose is going |
| Green circle with ticks | Where the ship is drifting |
| Pink circle with a cross | The opposite. Push that way to slow down |
| Orange brackets, or an arrow at the edge | What you are locked onto |

- **T** locks onto what is in the middle of the view: a ship, a torpedo, wreckage or lost freight. T again lets go. Speed is then shown relative to it.
- **X** holds back all drift you are not asking for, so you end up matching the lock, or stopped if there is none. You can keep steering.
- **Z** does the same all the time, but gently.
- **H** keeps the nose on the lock, even after you leave the helm. Moving the mouse takes over again.
- **R** switches to free spin, where the mouse adds spin that nothing removes.
- **Shift** or the wheel zooms in. The mouse slows down to match, so a zoomed view steers in small, precise steps. The guns, the torpedo camera and your visor zoom the same way. Taking or leaving a station resets it.
- Leaving the helm holds the heading, except in free spin. If guidance loses power you are left with free spin too.

### The command deck

Every new ship is built around one, two tiles wide and three long. The captain sits in front. The navigator's radar is on the starboard wall: take the seat, or just walk up to the glass, and click a contact on the disc or in the list to lock the whole ship onto it. Lines show how far above or below the ship each contact is. At the seat, T or the wheel moves to the next one.

The bunks and lockers are aft, along with two of the four doors. Lockers take tools as well as boxes. Hold a tool, face an empty locker and press R. Click it with empty hands to put it back on your belt.

Ships saved with the older one-tile bridge still load and fly. They have no radar.

### Spin

You and loose objects float freely. When the ship turns, the hull moves around you, and it feels like being thrown outward. The suit jets can keep up with about 0.7 g. Past that you end up against the outer wall. The visor shows how hard the spin pulls where you are. Hold X near a surface to hang on, up to 3 g.

Indoors, a steady pull of 0.1 g or more becomes gravity. Your view turns until your feet point outward, WASD walks along whatever is now the floor, Space jumps and C crouches. Keep holding Space to add the jets. A long ship spinning end over end becomes two towers, with the bow and stern at the bottom, so close hatches to stop a fall and hold X with WASD to climb. To set it up, press R at the helm for free spin, get the ship turning with the mouse and leave with F. The pull is stronger farther from the middle.

On yard ships in free spin a working helm holds a fast spin on a steady axis, with a short RCS burst to line it up and then flywheels alone. Without power most ships flip over when spun nose over tail. With assist off (Z) the suit does not follow the ship at all, so your view stays fixed on the stars. A safety line stops you 32.5 m out from the nearer ship.

Ships turn about their center of mass, which shifts as fuel burns and pieces come off. A lopsided ship tumbles.

### Air and foam

Holes in the hull let the air out, and pull you and anything loose toward them. The ship drifts and turns slightly the other way. Small ones take a minute to empty a room, larger ones seconds, and a large one can throw you out. Rooms joined by open hatches share their air, so close hatches with G to save the rest. Nothing refills the air yet.

Press 3 and hold the mouse button to spray foam. It sticks to the edge of a hole and swells into lumps that pile up over the gap and the wall around it. A patch stays until you cut it out. Work around the rim of a large hole, since there is nothing to catch foam in the middle. Any hole can be closed, but wide ones take far more foam. Escaping air drags the spray along, and foam that misses shrivels up. A full sprayer holds 120 globs. To refill it, take a foam canister from an airlock or storage room and click again.

A life support room refills every docked room with oxygen made from fuel, which costs next to nothing. It fills one empty room in about 20 seconds, or several more slowly, and keeps up with a small leak but not a larger one. Air lines come with every docked door frame. Touch a room on its panel to open or shut that valve. The panel marks rooms with too little oxygen, and an alarm sounds on the visor if life support is damaged, switched off or out of power or fuel.

You start without a suit. Click a white locker to put one on or take it off, which takes 5 seconds. They are on the command deck, in airlocks and in the locker room, which has four along with foam and hull plates. Ship controls do not work in a suit, but tools do. Without a suit you last 30 seconds where there is no air, then black out and start over. Getting back into air restores your breath.

Airlocks and loading bays have a pressure switch, a black box with a mint and a red stripe in the corner by the inner hatch. Click it to pump the air out, and again to let it back in. Each takes 6 seconds. Click partway through to turn it around. Both hatches need to be shut first, though the outer one can stay open while the air is out. Using it is optional. You can open the outer hatch at full pressure and let the air rush out with you.

Foam only keeps the air in. To rebuild what was there, press 5, stay within 2.5 m and hold the mouse button on the damage. The welder works inward from sound metal, replaces foam as it goes and brings back consoles and machinery, but not cut wiring. The hole from a fresh laser cutter takes about 30 seconds and half the plate in a full welder. Hull plates from small and large storage rooms refill it.

### Loose objects

Ammo boxes, supplies, crates and containers are real objects. With hands selected, click one to take it. Aim at a free slot of its size or larger and click to secure it there, or click elsewhere to let go. Loose objects drift when the ship accelerates.

Small storage has 18 small slots, medium storage 10 medium slots, and large storage 3 large and 15 small slots. Racks and lockers go outside. The loading bay has a wide outer door, and only cargo ports and the bay door are wide enough for containers.

Point defense is on from the start. It fires at torpedoes from other ships within 90 m by itself, if its own hull is not in the way. It cannot stop slugs.

Guns, tubes and point defense reload by themselves from any MAGAZINE on the same copper trunk, one case every 4 seconds. In the yard, point at a magazine, or pick one from the list, and press 1, 2 or 3 to add a case of slugs, shells or torpedoes. It holds ten, so a new case replaces one of whatever there is most of. Without a magazine, carry a case to the weapon's room and click. Ammo boxes also refill chain guns and point defense.

Hatches start shut and have windows. A hole then empties one room rather than the ship.

## Controls

| Input | Action |
| --- | --- |
| Mouse, arrows | Look, point the ship or aim gun |
| WASD, Space / C | Forward, left, back, right, up / down |
| Q / E | Roll |
| X | Brake, hold on, or climb with WASD in spin gravity. At the helm, match speed with the lock |
| Shift, Z | Faster suit movement, toggle suit stabilization. At the helm, Z toggles drift damping |
| T, H | At a console: lock on or let go, keep the nose on the lock |
| R | At the helm: free spin. On foot: put the tool in hand into a locker, or let it float |
| Alt | Hold to look around from the helm |
| 1 / 2 / 3 / 4 / 5 | Hands / laser cutter / sealing foam / collar saw / welder |
| Left click | Touch, cut, saw, shoot, launch or detonate. Hold to spray foam, weld, fire the chain gun or cut with the beam |
| Wheel | Zoom in, up to 10x. With the laser cutter out, tool diameter from 20 cm to 1.7 m |
| Middle click | Jump to 4x zoom and back |
| Shift at the helm or a gun | Hold for 4x zoom |
| Right click | Put tool away, leave a station or let go of a torpedo |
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

The inventory is a fixed set of tools. Suits carry one object at a time. The raider has no crew or AI and never fires. Only a lack of air can hurt you, though blasts throw you about. Collisions push ships apart without damage. No audio, multiplayer or save system. The suit has a 32.5 m safety line to the nearer ship. Objects do not collide with each other or fit through a doorway narrower than they are. Detached pieces drift and spin, block the suit and cast shadows. They do not run independent electronics, fight, collide with each other or support further carving. The engine caps debris at 32 bodies and 64 MiB per reset. Tiny chips are discarded, and when it is full the smallest piece goes first. Reset if stranded.

## Development

Add `--ship 0` to an offscreen render, or a path to a saved ship, to view a yard-built ship. Its views are yard, cutaway, deck, bunks, quarters, nav, zoom, zoom-helm, duel, mate, duel-over, lobby, lock, lock-nav, lock-edge, helm, power, engine, rail, hull, hot, carry, foam, weld, leak, leak-behind, life, locker, locker-room, airlock, split, and a part number with an optional -aft.

Add `--part ENGINE` to the yard view to choose the part being placed.

Run `cargo test --locked --release -- --include-ignored` for simulation and GPU tests. Offscreen example: `cargo run --locked --release -- --render rail.png 1120 8 rail`. Views include spawn, helm, power, branch, rail, shot, split, cabin, stern, cut, hull and help. Append --clean to hide visor text while preserving physical screens. See ARCHITECTURE.md for implementation details.
