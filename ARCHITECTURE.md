# Nominal 0.4.1 engine notes

## State and coordinates

The library runs without a window or GPU. Sim owns the fixed 60 Hz clock, ship, suit, tools, turret and debris. The executable uses Bevy App and ECS to host the game and renderer. Desktop events issue actions and fixed-step inputs. The CLI, replay and tests exercise the same simulation.

The primary hull occupies a 448 × 448 × 512 grid of 5 cm cells. Each byte stores a material. Bricks contain 8³ contiguous bytes. The CPU retains a design mask to locate an opening for spraying foam. No tool copies original materials from the mask. The retractable hatch stores its own cells, including cuts, between moves.

Flight holds world position in metres, orientation, velocity and world angular velocity. Body commands produce bounded angular acceleration with greater authority about the roll axis. A scaled-axis quaternion integrates spin even with the drive off. This is an approximate axis response with fixed coefficients. That describes the stock ship. Yard ships use a live inertia tensor, described below. The brake applies bounded opposing acceleration.

## Components and controls

The inline manifest owns the axial collars. A starboard port on the distribution bay feeds the T adapter and a side-mounted weapon pod. The gun has a pod ID, pack, terminal, physical conductor and switchable circuit. Its berth and cable geometry are authored in ship.rs. This applies to the stock ship only. Ships from the yard are described next.

Material IDs 15 through 18 and 26 carry five 32-column character surfaces. The last is the radar, which also has two one-bit pictures drawn by radar.rs over the text. The CPU builds a glyph atlas and screen state in hud.rs. The trace shader samples the exact ray hit inside each voxel face at eight glyph pixels per cell axis. The visor pass is independent. Sim::point intersects the same planes and Sim::click maps local coordinates to circuit rows. Material IDs 19 through 21 are physical grip voxels. The breaker and station latches rotate between two discrete positions. Station actions stay in first person.

The gun uses clamped yaw and elevation. The exterior rail pair uses oriented box intersections in the traversal shader, sharing the same pivot as the sight. A shot checks barrel clearance, applies recoil and requests a temporary bus load. The power solver distributes surplus and deficit among connected packs, then evaluates isolated loads. Sustained unmet demand trips the master. A weapon requires a main feed.

sensors.rs is the station beside the helm. Station, in Sim::nav, belongs to the ship, so its page is shared. Sim::model projects the rooms, and Sim::scope the radar, for drawing as well as for clicks, so it uses crate::maths. Sim::nav_key turns a place on the glass into a Key and Sim::press acts on it, and glass.rs in the program draws the same layout. The picture behind the text is radar.rs's Picture, 768 by 576 with four bits to a pixel, at the end of the words from hud.rs. The room cameras are Ship::eyes, hung by sensors::hang before equipment goes on. Their picture is an eighth screen in the monitors of the uniform, laid over material 26. Venting is Cabin::dump, which counts as held, so life support leaves the room alone. A life scan stores only its age. Sim::contacts works out from that what it has reached.

auth.rs decides who a door opens for. Vessel state has the side that holds the keys, Sim::keys, and each Hatch whether it is locked. Sim::barred asks about whoever is in front, so foe.rs uses it for the enemy crew's routes too. Sim::step_doors shuts locked doors and colors their strips, in the blueprint as well.

## Yard-built ships

modules.rs reads the catalog from modules/*.toml, which build.rs embeds in the binary. A Module is an index into it and dereferences to its Spec. Spec::stats(run) returns the stats for a production run by hashing the module id, run and stat, so only the run number is saved. Bad entries become messages in Catalog::errors, never panics.

parts.rs holds Design: hull modules on the tile grid, and Gear on their hardpoints. Design::fits and Design::fits_gear are the only placement rules, used by the editor and the file loader. yard.rs turns a Design into voxels. Modules are drawn in local cells and turned by a Basis. Hull modules have 24 orientations, numbered in parts::rotate, and equipment stands on a face. Doorways have the same outline from every side, so tipped parts still line up. Shells stop short of the tile edge and only mated ports are bridged, so neighbors that are not joined stay separate bodies. Copper is laid along a route in ship axes that does not depend on how parts are turned.

Both kinds of ship produce the same Ship. Each pod has a Mount with its console, screen, grip, seat, battery and feed cells. Equipment is a pod too, fed by its host. It works while its root cell and that feed survive. Ship::inspect floods copper from each reactor and calls the island with the most working reactors the bus. Circuits that share a row switch together. The two kinds differ in lighting zones, which are tiles or Z ranges, and in handling.

systems.rs runs only for yard ships. Sim::weigh totals mass and its moments when the hull changes. Sim::muster adds fuel and secured freight each tick, moves Flight::pivot to the center of mass and lists every nozzle. Sim::run_systems moves fuel and heat.

thrust.rs treats engines, thrusters and flywheels alike. Each Nozzle is a force and a torque about the center of mass. Rig::fire finds the throttles that come closest to the wanted acceleration by bounded least squares, one nozzle at a time, starting from the last tick's answer. Authority is the same solve for each of the twelve directions, redone when the nozzles or mass change. Flight::coast conserves angular momentum, so lopsided ships tumble. When nobody steers, Flight::wobble asks the same nozzles to bring a fast spin onto the nearest principal axis, where flywheels alone can hold it.

suit.rs and items.rs keep everything in ship axes but move it by Motion::carry, which converts to a straight line in space and back. Centrifugal, Coriolis and thrust effects all follow from that, for the stock ship too. Suit assist is a velocity controller with limited thrust. Sim::sense averages the centrifugal pull into Footing::down. While that is set, Sim::walk replaces Sim::float: a leg spring holds the eyes above the floor found by sweeping a small sphere along down, and friction, legs and jets each have a limit. The apparent acceleration that Motion gives is canceled in full only by feet or a grip. Each pod has a temperature and exchanges heat with one coolant loop. A pod with a Fault is off, which Ship::solve treats like an open switch. The crew and loose objects do not push back on the ship, but escaping air does. Air::vented says how much left through each pod, and Cabin::recoil turns it into kicks at the openings.

items.rs has loose objects in the ship frame. They sweep one axis at a time as upright boxes, whatever their drawn rotation. A slot holds its item while the tray's root cell exists. The shader draws up to 48 of them as oriented boxes, nearest first. In compact mode they do not cast shadows.

A tool is an Item while it is stored and a place in Sim::belt while it is carried, never both. Sim::tool is the one in hand. Item::fill keeps the level of a sprayer, plate or tank that was put away, and the level of the one carried is in Sim::foam or Sim::back, so nobody can carry two of a kind. Sim::outfit makes sure each ship starts with one of each. Hardpoints with a slot number of INSIDE or more are on the inner walls of a hangar, and their `dir` points into the room. Such gear skips the checks for hull around it, and Pod::inside marks it for the cameras and lamps.

editor.rs has the camera, picking and edits, without window types. Picking tests boxes so the previewed part cannot get under the mouse. Each change assembles a whole new ship, and Volume::succeed uploads only the bricks that differ. To add a module, see modules/README.md. To add a behavior, extend System, give it a circuit in yard.rs and act on its stats in systems.rs.

## Two ships

encounter.rs holds the second ship. A Vessel is every field of Sim that belongs to a ship rather than to the crew, listed once in the vessel! macro. The crew is always on the ship in Sim's own fields, and the other waits in Sim::other. Boarding swaps the two sets of fields and moves the crew's position, velocity and view into the new axes, so walking, tools, hatches, consoles and spin gravity need no special cases. Sim::choose_ship does it when the crew is inside the other ship, or outside and nearer to it.

Sim::visit swaps, runs a closure and swaps back. It steps the other ship and applies damage to it. Add new ship state to the vessel! list, or it will stay behind with the crew. Link converts places between the two sets of axes, and Sim::strike finds the first thing a ray hits on either hull.

Hulls collide by testing cells of one against the other where their bricks touch, and trade one impulse along the thinnest side of the overlap. Sim::touch remembers which side that was until they part, since the speed says the opposite after a bounce. Autopilot is just the brake held down.

camera.rs has the cameras and the helm screens. A camera pod has a facing and a view: an eye and a turn in ship axes. Sim::sight is what the pilot is looking through, and lock-on, zoom and the flight marks all use it. Flight::view turns the controls to match the chosen camera, and Flight::bow is the side that H keeps on the target. Sim::camera is simulation state, changed only through an Action, because it changes how the ship steers.

track.rs lists what a ship's sensors see. Ships, torpedoes, wreckage and loose items carry serial numbers, so a lock survives reordering. Sim::lock belongs to the ship and is swapped with it. Sim::keep_lock runs before flight each tick: it drops dead locks, sets Flight::reference to the target's velocity for X and damping, and moves Flight::goal when the nose follows the target.

Flight::steer turns toward Flight::goal at the fastest rate that still leaves room to stop with the authority the ship has left. It returns an acceleration, which the thruster allocator then does its best to supply. Free spin and ships without guidance skip it and use the bare mouse torque. Flight marks on the screens go through the leak uniform rather than View, since they change every frame.

torpedo.rs keeps torpedoes, fragments and flashes in world space. Torpedoes are drawn from a small model at the start of the debris atlas. Sim::nose is the view from the one somebody steers. It goes on the large screen of a weapons station, or fills the view in an old torpedo room. Many hits land within a few ticks, so Sim::crack puts off the search for loose pieces until they are over. The volley costs one search per ship.

A weapon is equipment on a hardpoint. Sim::guns has a Turret for each, with its gimbal at Mount::seat and an Arc that depends on the side it stands on. Turret::view is its camera, which sits on the line of fire, so the middle of the picture is what gets hit. Sim::armament lists the weapons outside in the order of their keys. At a weapons station Sim::gunner is the one that Sim::camera picks, and Sim::manned keeps two people off the same one. The stock ship and old gun rooms have the gun in the pod of its own console. yard::port looks for a clear patch on the inside of the wall behind a weapon and draws the loading hatch there. Its corners are in Mount::port, and Sim::offer loads a case through it. Sim::muzzle checks the barrel, and refuses to fire while the ship itself is in line.

gunnery.rs keeps slugs and shells in the same list, and moves each along a segment per tick. A shot has a budget of hull cells. Every solid cell costs its toughness and every new layer costs a little more, so a slug stops after a few walls. A shell stops at the first hull cell, though it tears up equipment. Sim::wear counts the shells that each brick of hull has stopped, and a chip breaks off once there are enough for its toughness. Point defense fires ordinary shells that do no harm to a hull. Sim::defend swings Pod::aim at a limited rate and settles before firing. It leads by a guess at the course that lags behind the real one, kept in Pod::mark, and scatters more the further out that guess is, so a turning torpedo is harder to hit. The beam cutter is a short ray. Sim::sweep moves the cut toward the aim one slice a tick, in the axes of the ship being cut, so there are no gaps however fast the aim or either ship moves. Sim::slice goes through a whole room at once. Pod::whole is the cell count of delicate equipment when built. Losing a little stops it, and losing more makes Sim::fracture cut it off its mount.

fracture.rs looks for loose pieces with bit masks, one brick at a time. That takes about 2 ms, which matters because the chain gun and beam need it several times a second. The part with the anchor stays the ship. A wreck has no anchor, so its biggest part does. A Body keeps the cell coordinates of the ship it came from for as long as it exists, however often it is cut. A piece that finds no room stays on the wreck until there is some.

On the GPU each ship keeps its own cell buffer, numbered by Sim::slot, so boarding uploads nothing. The shader traces the other hull in its own axes and shades it there, with `deck` choosing which cells, sun direction and lights apply. The two ships do not cast shadows on each other.

life.rs runs the life support plants each tick from Sim::breathe. yard.rs lays air pipes, materials 30 and 31, in ship axes right after the copper: along the ceiling center, around deck hatches, and between decks beside the copper and across from its riser. yard::vent hangs a grille under the pipe in each tile of a room that holds air, wherever storage and machines leave space, and Ship::vents lists them. They are for show: the plant fills a room through its pipe. In a hangar they only join its doors and the oxygen station, along the walls beside them and around the edge of the ceiling between different walls. After damage Cabin::check_pipes floods them from each plant's Mount::air, and the plant reaches every pod whose own box the flood touches. Air::fill shares its output, and the fuel comes from Ship::drink. Valves live in Cabin and are touched through panel material 27.

airlock.rs runs the pressure switch in every pod with an airlock or cargo door fixture, and the buttons that yard.rs finds a place for outside each of its hatches. Its state sits in Cabin::locks, and Cabin::held keeps life support out while it is in use.

locker.rs holds the crew member's suit, the change timer, its oxygen and the time spent without air. This belongs to the crew rather than a ship, so it is not swapped when boarding. On a job Sim::rescue brings somebody who blacks out back to the deck.

## Combat

body.rs has people. A Frame is six capsules that hang from the eyes, and Posture is how: settle_body turns and folds it until it fits the room. Sim::people_on tests a segment against everyone on both ships. Shots, fragments and splinters all go through it, then through Sim::wound. Health::suffer applies one tick of everything else: bleeding, exposure, heat, G force and stun. The constants at the top are for balance.

foe.rs runs a hostile crew. A Foe is a Crew, the same struct as a player's, with a Mind that decides what it wants. Sim::with_foe swaps one in front, so it moves, shoots, sits at consoles and suffers through the same code as players. All of them step while their ship is in front. Sim::route finds the way through hatches on a grid of 8 cells. Pilots return an Input from Sim::enemy_helm.

ruin.rs has Sim::gouge, which every violent cut goes through instead of Volume::cut. It counts the cells that each pod loses in Pod::scars, with extra for cracks, and may start a fire. Past RUIN the pod is doomed, and Sim::fall_apart blows it up along with the next search for loose pieces. It also clears the blueprint, so the welder has nothing to go by. fire.rs has the fires, which belong to a ship. arms.rs has hand weapons, the extinguisher and charges, and bounty.rs the contract: the enemy ship, winning, and the tow home.

Sim::foes, their health, charges and fires all run in lockstep, so take randomness from Ordnance::roll only.

## Salvage

salvage.rs has the job. Sim::salvage puts a ship beside a wreck, which is one of the example ships with holes in it, no power and no air, made from a seed. A Find is the box of cells a valuable part takes up in the wreck, and how many of them were solid. Because pieces keep their original coordinates, Sim::appraise only has to count cells in that box to tell whether a piece has the part and whether it still works. It does so again whenever a piece changes. Body::worth is the answer. When little is left of the wreck, Sim::crumble turns the rest into one last piece, and Sim::other is None from then on.

press.rs has the compactor and its cubes. Press is what waits inside it. A Pile is a grid of places for items of any kind, on the compactor's tray, in a pen or on a rack. While an Item is stored there it is drawn into the hull as cells, with materials from press::PAINT up for the colors in items.toml, so it costs nothing to show, blocks the way like a wall and breaks off with the hull. Taken out, it goes back into Sim::items. Cubes and crates are items with a worth, and sell from piles and slots alike.

haul.rs moves pieces. Everything that pulls uses the same `pull`, a spring with a limited force: hands, the arm and nothing else. A piece in a hold that has slowed down is clamped: Body::rest is its place in the axes of that ship, and carry_pieces keeps it there. Its mass counts as the ship's. Collisions follow points on the outside of one thing into the cells of the other. Sim::reach finds the first thing a tool meets on either hull or a loose piece.

arm.rs is the robot arm. The operator moves the gripper, and the two booms are worked out from there, for looks. They pass through things, but the gripper does not. What it pulls on pulls back on the ship.

## The station and trips

station.rs has what lies between jobs. The station is the second ship while the crew is there, exactly as a wreck is on the job, so walking, air, hatches and stacking work on it without any code of their own. It is an ordinary design, ships/station.txt, made of parts from modules/station.toml that the yard does not offer, and it runs on an oversized reactor. Sim::step_voyage puts it back at the origin at the end of every tick. Sim::station starts a game there, and Sim::salvage starts one at a wreck, for tests and renders.

The crew's own ship is the same Vessel for the whole game, with its damage and cargo. Only the other one is traded: Sim::arrive drops everything that is not aboard, and calls find_wreck or moor, which hand the new hull to Sim::meet. That compares it with the hull it replaces, so that only the difference goes to the GPU. Loose items on the station wait in Job::locker. Pieces of the wreck being left get an owner number of their own, as do its Finds, so that a piece in the hold is still judged by the wreck it came from. Job::finds only ever grows, since cubes and crates refer to it by index.

Dock says whether the clamps have the ship. The berth is worked out from the two hulls: the ship is turned so that its airlock faces the station's, level with it, and kept a little clear. While the ship is held, pulled in or on a Trip, place_ship moves it along with the pieces in it, and its velocity stays zero, so nothing aboard is thrown about.

Job::gate is the middle of the ring. When the ship is in it and Sim::departure finds everyone seated, a Trip begins: Spool, Burn, Transit, during which the places are traded behind a dark screen, and Brake. From Burn on, Sim::act ignores everything. The speeds on the display and the dust going by are only for show. Game::sky turns the stars for every wreck, again only to look at.

The screens on the station reuse the pages of the helm, drive and weapons consoles, filled in by hud::station, and clicks on them go to Sim::touch_station. The shipyard's desk only sets Sim::desk. The window then puts the running Sim on a shelf and opens the editor, and a finished design comes back through Sim::refit. With a friend, the shelved game keeps running and the design goes to both computers as Action::Paper, four bytes at a time.

## Two players

coop.rs has what two people do on one ship and net.rs the connection. Both computers run the whole simulation and send only controls, since the hulls are far too large to send. The host sends its ship and the seed of the job at the start. A Frame is one player's Input for a tick plus the Actions they pressed. Neither side runs a tick until it has both frames for it. Frames are sent two or more ticks ahead, from the ping measured in the shipyard, so controls act about 33 ms late. The side that runs ahead slows by 3 percent.

This only works if both simulations are identical to the last bit:

- Sines and the like come from the libm crate, through maths.rs and glam's libm feature. The system's own may differ between versions of macOS. Do not call f32::sin and friends in the simulation.
- Never let the order of a HashMap, the clock or a track::serial number decide anything. Serial numbers differ between the two computers.
- Every key that changes the simulation is an Action, handled by Sim::act. The window loop must not touch Sim directly.
- build.rs numbers the build by its sources. Two games with different numbers, extra modules or processors refuse each other.
- Once a second both sides compare Sim::digest, and a difference ends the game.

A Crew is every field of Sim that belongs to one person, listed in the crew! macro like the vessel! fields. Sim's own fields hold one, and Sim::mate the other. swap_crew trades them, and the ships too if they are on different ones, without any arithmetic, so doing it twice restores every bit. The first player is in front between ticks on both computers, and the guest's game swaps only to draw. all_aboard runs something for each person on the current ship, each_crew for each person anywhere, and tell sends a message to one of them.

## Fracture and sealing

Subtractive actions run a six-neighbor connectivity pass. The group containing the bridge anchor stays in the parent frame, falling back to the largest group if that cell is lost. Other groups of at least 32 cells enter a bounded dense atlas. Linear velocity includes the parent angular contribution at the bounding-box center plus a small separation impulse. Spin inherits parent angular velocity plus a tumble. The GPU transforms rays into each moving grid and compares nearest hits for primary, shadow and indirect rays. Suit collision uses the same transforms. Large cuts can stall a frame. When the atlas is full, a larger piece replaces the smallest one.

The hand laser (Sim::step_torch) cuts deep lines through the sector swept since the last tick, but only in loose pieces and in the derelict. The mount saw (step_saw) moves the box of cells of one mounted piece of equipment, a salvage::Fitting, into a Body of its own with Debris::free_from_hull or free_from_piece. The same connectivity code then finds what else came loose. foam.rs moves globs of foam with Motion::carry, like loose items. A glob that lands within reach of missing blueprint cells becomes a swell, which adds a rough lump of solid material 14 a few cells at a time. Lumps ignore the blueprint apart from a slight preference for gaps. New cells need something solid beside them, which may be more foam. Globs that land away from damage are removed. If foam overlaps surviving material in the original mount of a nearby aligned body, the body snaps back using only its actual surviving cells. The approach approximates adhesive capture. It does not solve rigid-body constraints. Foam is permanent until cut. It cannot substitute for copper, power packs or console cores.

weld.rs copies blueprint cells back into the hull, nearest to the aim first and only beside solid material that is not foam. It skips grips. Once nothing is left to rebuild nearby, it strips foam that covers no gap. Leaks are measured on every pass. Wiring, mass and loose parts are checked when the arc goes out. Structure and copper are worked on at once, at separate rates and from separate supplies. Structure comes from the plate in Sim::back, and copper from Weld::wire. Each cell is a Chip in Weld::chips until it lands, 0.4 seconds later, and only then changes the hull, so everything is always on the plate, in flight or in place. pack.rs draws what is left of a plate as at most three boxes out of one model. Chips borrow places from the items in the uniform, which has to stay within 16 KiB. WIRE_USE is what a cell of copper costs. At 0 copper is free, wire is not shown and Sim leaves WIRE out of storage. At 1 all of that is on.

brownout.rs turns the load into the brightness of the cabin lights, Ship::brightness. Ship::limit is reactors plus what the batteries can keep up for five seconds, which is where the breaker trips, or soon will. Flicker is a function of the time alone, and Ship::sag smooths the draw of the guns. One number covers a whole ship, in sys.w of the uniform.

beacon.rs decides which rooms are in trouble. yard.rs puts an emergency light, material 12, in every tile people can enter, on the first flat patch that is clear of storage. Power ports are equipment on `inside` hardpoints, System::Socket, each with a one-cell copper wire that yard::lead routes along the surfaces to the trunk. Its Mount::feed is the port's end of that wire. A room's doors and its ports keep out of each other's way in Design::fits. Lit lights are one bit per tile in View::beacons, and the shader adds their red to the cabin lamp. backup.rs hangs emergency life support on them, a Unit in Sim::units made of hull cells. It runs after the plants in Sim::replenish, for the rooms that Cabin::reach finds through open doors and no plant feeds. Sim::aimed_socket and Sim::socket_live are there for whatever gets plugged in later.

A push off a wall sets Footing::coast in suit.rs, which keeps the jets out of it until a key is pressed or something is hit.

pressure.rs holds the rules for cabin air and every balance number. breach.rs remembers which cells were open air in each pod, and after damage groups missing wall cells into holes that join that air to space.

## Rendering

The wgpu compute pass traverses the main grid with empty-brick skipping. Material 28 is a screen. A ray that hits one carries on in the same direction from the far side of the armor, nine cells on, and the result is tinted. The picture therefore lines up with the guns and the flight marks as a window would. Ship::picture decides which rooms have one. Material 29 is a helm screen. A ray that hits one starts again from a camera, in the direction of that spot in its picture. The monitors uniform holds five rows for each of the seven screens, and their labels are text from hud.rs. Mount::plate is the armor around it. It doubles the toughness, and Sim::muzzle lets barrels through. Direct sun uses shadow rays, with cabin fixture samples, approximate bounce light and temporal accumulation. Motion and changing screens reset history. The resolve pass performs limited bilateral filtering, glow, tone mapping and visor composition. It also draws leak vision from its own small buffer, filled from Sim::leaks each frame, so the animation does not reset history. Only changed hull bricks and newly packed debris require geometry uploads. The display pass letterboxes the internal image. The Apple build targets Metal through wgpu. The automated graphics test runs offscreen on Linux using Vulkan.


## Mac startup

Graphics initialization waits for the first redraw. Each stage is logged by diagnostics.rs. An initialization panic is caught before returning to the native event loop, leaving the window available for closing. A native termination outside Rust may still end the process.

The Mac default removes indirect-light and reflection code before shader compilation. Secondary shadow rays in compact mode traverse the main hull. Primary rays still include the carriage and moving debris. Both paths use a 16-byte normal field in the hit structure to avoid packed float3 math in generated Metal. The renderer catches pipeline validation and internal errors and retries the other pipeline once. The full path is selectable with --full and the compact path with --compact.
