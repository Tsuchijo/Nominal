# Ship systems spec: power, data and life support

Draft for review. Pressure, leaks and airflow work on yard-built ships, in `src/pressure.rs` and `src/breach.rs`. Life support refills pods, in `src/life.rs`. Air pipes, power ports, emergency lights, the back slot and emergency life support are built too. Separate power networks, diagnostics, data and pairing are not started. Heat, radiators and exterior equipment are already in the game. Items marked **Proposed** are suggestions that still need a yes.

## Doors

Every mated door carries the same services, laid out so that either pod can face either way.

| Service | Position in the collar | Joined by |
| --- | --- | --- |
| Power | Bottom center | Docking, automatic |
| Air | Top center, in line with the ceiling pipe of the ship | Docking, automatic |
| Diagnostics | Alongside power (**Proposed**) | Docking, automatic |
| Data passthrough | Left and right, as a matched pair | Player |

Facing doors mirror each other, so the left port of one pod meets the right port of the next. Both data ports must therefore be equivalent.

Deck hatches can meet at any quarter turn. **Proposed:** keep using one fixed ship-relative corner for services, as the copper riser does now.

## Diagnostics chain

- Pods pass their status from door to door with no player wiring.
- The bridge lists every pod with the state of its power, air and data.
- A pod is reachable if any unbroken route of joined doors leads to the bridge. A straight ship loses everything past a cut. A ring survives one cut.
- **Proposed:** an unreachable pod shows NO SIGNAL with its last known state. That is different from OFFLINE, which means the pod reported a fault.
- **Proposed:** diagnostics only report. They never carry commands.

## Data wiring

- Players wire subsystems themselves. A terminal and device in the same pod connect directly. In different pods, the cable uses the passthrough ports of each door between them.
- Each cable has an ID, two ends and a list of the cells it occupies. It works while all of its cells survive. Touching cables stay separate.
- Cutting a cable stops remote control. Controls on the device itself keep working.
- Foam does not repair a cable. This matches how copper behaves.
- Wireless control is a possible endgame upgrade.
- Bandwidth is not planned for the first version. Add it only if playtests need a reason to limit how much shares one link.

## Pairing

- A controller lists the devices on its network and the player picks one.
- Each device gets a random RRGGBB value. Screens show the hex code as text on top of that color. The text switches between black and white for contrast.
- The value must be unique on the ship and is saved with it. **Proposed:** reroll values that look too close to one already in use.
- A device is locked to one controller. A basic controller runs one device. Higher tiers may run several.
- **Proposed:** a pairing survives a cut cable and resumes after repair. The device's own controls can clear the lock, so losing a controller never strands a device.

## Pressure

Goals: a small leak is slow and survivable. A large one throws the player and loose objects out. Depressurizing never damages the hull.

- Pods hold pure oxygen at 0.2 atm. That is about as much oxygen as normal air, with a fifth of the force on a breach. Fires burn faster in it than in normal air.
- Each pod stores one pressure value. Truss has none.
- A closed, undamaged hatch is airtight, so shutting it isolates a leak.
- The visor rings every leak, amber for small ones and red for large ones. The ring is dashed when something is in the way. V turns this off.
- The foam is meant to be silicone filled with aluminum hydroxide, which keeps it from burning in pure oxygen.
- Foam is airtight and permanent. It has to be sprayed around the edge of a hole, piles up into a rough patch, and runs out. Any hole can be closed, but wide ones take far more foam. Canisters refill it. Escaping air drags the spray along.

Leaks use fixed times instead of real flow rates. Pressure falls in a straight line from full to empty over the time shown.

| Breach | Time to empty a full pod | Proposed size, in 5 cm cells of open area |
| --- | --- | --- |
| Small | 180 s | Up to 16, about a 20 cm round hole |
| Medium | 45 s | 17 to 80, up to about 50 cm round |
| Large | 15 s | 81 to 1,599, big enough to fit through, including an open door |
| Missing wall | Instant | 1,600 or more, about two thirds of one wall |

Under these sizes the smallest cutter setting makes a small breach. A clean railgun hole and the largest cutter setting are both large.

All times, size limits and push strengths live together in one settings block, so they can be balanced without touching the rest of the code.

**Proposed** rules for combinations:

- Holes in the same pod add up, and the total picks the row.
- Pods joined by open hatches share air. The leak time is multiplied by the number of pods sharing, so closing hatches saves the rest of the ship but empties the leaking pod sooner.
- A missing wall empties only its own pod instantly. Pods open to it lose air as if they had a large breach.

Airflow:

- Air pushes the player toward the hole. The push grows with breach size and pressure, and weakens with distance.
- A missing wall leaves no air to keep pushing, so it gives one gust instead, about 3.8 m/s beside the hole and weaker farther away.
- The suit is about 52 cm across, so small and medium holes pull and pin but cannot eject. A large one can.
- **Proposed:** a player holding a station stays put. Letting go exposes them to the flow.
- Loose objects get the same push. Secured ones stay put.
- The ship is pushed the opposite way, from where the hole is, so a leak away from the center of mass also starts a spin. An open airlock does the same.
- That push is half of what is realistic for the amount of air lost, which felt like too much. Emptying one room moves a Scout about 1 cm/s and turns it about 0.25 degrees per second. It grows with cabin pressure, so 1 atm would give five times as much. `thrust` in the settings block scales it, and 1 is realistic.

## Life support

Built. It is a standard one-tile room with its own oxygen tank.

- One plant fills an empty pod in 20 seconds. Several pods share that output, so they fill more slowly.
- It draws ship fuel for the oxygen, about 3.4 kg per room. The cost is not meant to hurt. The urgent repair is the punishment.
- It keeps feeding pods that leak. When it has only that pod to fill, it beats a small or medium leak, but not a large one.
- Each pod has a manual valve on the panel. Automatic shutoff could be a later upgrade.
- The panel warns of an O2 fault in any pod below 0.15 atm.
- If it is damaged, switched off, or out of power or fuel, it stops and an alarm trips. Air already aboard stays good.
- Players never place air lines. They come with docking.
- Pipes run along the ceiling of the ship, white with mint bands, and can be broken. Everything beyond the break is cut off unless there is another way around. The repair tool rebuilds them. Foam does not.
- Vents hang under the pipes in rooms people use. They are only for looks.
- Emergency life support, below, is the backup.

## Power ports

Built, in `src/beacon.rs` and `src/yard.rs`.

- A port is small equipment that the player adds in the shipyard, on the side wall of a room or in a hangar. Only the command deck comes with one, on the front of its lockers.
- A thin copper wire joins it to the trunk of its room. Cutting the wire kills the port, and the repair tool brings it back.
- It is live while the ship has power, or while its room has a charged battery.
- Emergency life support is the only device so far. Devices do not add to the load on the ship yet.

### Consoles as devices

**Proposed**, not started. Consoles would be fitted to a port like emergency life support, in three steps:

1. Wall screens for power, engines and life support. These control the whole ship today, so they need no pairing.
2. A screen of its own for each console, then pairing, so that a console can run one chosen device.
3. The seated stations: helm, weapons and robot arm. They need a chair, several screens and floor space, so they need a larger mount than a port.

Rules to go with it:

- The machinery stays in its room. Only the controls move.
- The reactor keeps a breaker handle of its own. A tripped breaker turns off every port without a battery behind it, so a breaker console on a port could not turn the power back on.
- Built-in consoles stay for now, so existing ships keep working.

## Emergency life support

Built, in `src/backup.rs`.

- It is worn on the back and fitted to a power port. It becomes part of the hull there, so it can be shot apart.
- It fills its own room, and others only through open doors. Rooms open to space or pumped out are left out.
- A tank lasts 10 minutes divided by the number of rooms it is filling. It drains only while a room is short of air. Tanks can be swapped.
- It has half the output of a plant, and leaves rooms that a plant feeds alone.
- Units and tanks are in small storage, the hold and the locker room.

## Emergency lights

Built. Every pod people can enter has a red light with its own cell, so it works without power until it is shot away. It flashes for a fire, a tripped breaker, lost life support, or low air in that room.

## Sensor station

Built, in `src/sensors.rs`. The radar beside the helm now has four pages: radar with a scan, room status and controls, room cameras, and what the scan found out about the ship nearby.

- It covers part of the diagnostics chain: a 3D model of the ship shows each room with its air, power and doors. A room cut off from the copper trunk shows NO LINK, and takes no orders. Once data cables exist, this should depend on them instead.
- Venting takes 8 seconds and goes out through the air pipes. It loses the air for good. Airlocks use their pump instead.
- Venting, and opening a door with no air on one side, need a second click.
- Doors can be locked, in `src/auth.rs`. A lock knows its crew, and needs power from the room on either side. Hostile ships lock all of theirs. Boarders can break a door, cut its power, or take all doors over at the sensor station.
- What a scan tells depends on the sensors fitted, in `src/scan.rs`. Any ship gets a name and a head count. A life sensor adds positions, and outlines through walls on the cameras (`src/outline.rs`). A system sensor lists weapons, systems and their value. A defense sensor draws the reach of working point defense on the gun screen, by the same rule the turrets use. Hostile ships do not scan you yet. Of an asteroid, a system sensor lists the richest seams of metal (`src/asteroid.rs`).
- **Open:** the three sensors draw no power of their own yet, and their prices are a first guess.
- **Open:** enemy crews never leave their own ship, so nothing tests the locks on yours yet.

## Drones

Built, in `src/drone.rs`. A drone bay (one tile) holds one, up to six bays to a ship. A drone control room flies them one at a time by the camera in the nose. Others hold their position.

- The whole bay is the airlock. The desk shuts its inner doors, pumps it out and opens it, and the switch by the door still works by hand.
- Two mounts take the same tools and weapons as the crew's belt, or a breaching charge each. The manipulator is always there. The tools run the same code as in a person's hands.
- A drone is a loose piece with a plan. It is cut, shot and hit cell by cell, and its parts work for as long as 60 % of them is left. The repair tool rebuilds it from the plan.
- Battery, range, speed and prices are a first guess, at the top of the file and in `modules/storage.toml`.
- **Open:** point defense ignores drones, and hostile ships do not fly any.
- **Open:** pairing. Any drone desk flies any drone of the ship.

## Repair bots

Built. `REPAIR_STATION` is an upright device with three bots and a screen. Two fit on a ship, and they share their settings.

- Bots use what is on the shelves: one canister or one hull plate each at a time. Copper is free, as with the repair tool.
- Leaks first, then welding. Settings: auto deploy, seal, weld, wires first, airless rooms, and 0 to 3 of each kept on the shelves.
- They never open a door between air and space, and keep out of airlocks in use. They go into a hangar only for supplies, not to mend it.
- They stay indoors, but reach through a wall to what is right behind it. Lost rooms are skipped.
- Nothing can hit or destroy a bot yet.
- Possible later: going outside through an airlock, taking damage, more bots per station.

## Viewing room

Built, in `src/lounge.rs`. Two by two tiles, with six seats and a screen on each wall without a door.

- There are eight walls, and one has to be a door, so there are at most seven screens. That is also how many the shader has room for.
- Each screen picks its own picture. Two side by side can be one. What they show belongs to the ship, so everybody sees the same.
- They also show the pages of the sensor station, each its own. Those are for looking at only, so they have no buttons.
- **Open:** only the room you are in has its screens on. Through an open door they look dark, as those of the other stations do.
- **Open:** it has no power ports, since the screens take up the walls.

## Energy plugs

- Built, in `src/plugs.rs`. Sockets: compact 1, standard 2, heavy 4, large 8, about 5 MW each. The number is the `plugs` stat.
- A plug lasts an hour at full load. It gives full output down to 30 % left, then falls to a quarter when spent. An empty socket gives nothing.
- Plugs and gauges are hull cells, so they can be shot to pieces. Repairs do not bring a plug back.
- The crafter in a hangar makes one plug from 250 kg of radioactives in 10 seconds.
- Radioactives do not hurt anyone yet.
- Reactors burn no ship fuel.

## Crafter

- Built, in `src/craft.rs`. One machine, part of every hangar, in the vacuum beside the cubes. The metal decides what it makes. Each recipe is a line in a table: a metal, how much, how long, how much power and which item.
- Tungsten: one case of railgun slugs from 600 kg in 20 seconds, at 14 MW. Aluminum: one foam canister from 60 kg in 5 seconds, at 3 MW. Iron: one pack of hull plates from 200 kg in 6 seconds, at 4 MW. Radioactives: one energy plug from 250 kg in 10 seconds, at 2 MW.
- Ice: 250 kg of ship fuel from as much ice in 5 seconds, at 8 MW, straight into the shared tanks. Splitting that much water would really take hundreds of times the energy.
- Plugs go first, then foam, plates, fuel and slugs. What there is no room for is passed over. Otherwise a ship with worn plugs could be stuck behind a case that it has no power for.
- It has a breaker row of its own. A ship that cannot spare the power trips its breaker.
- `CRAFTER_UNIT` is the same for the wall of a room, with a tray for two pieces. All crafters of a ship share their hoppers and make one thing at a time.
- Repair bots have a crafter in a room make what the depot is short of, but only while CRAFTING ORDERS is allowed on the depot. It is off to begin with. If it lacks metal or ice they fetch cubes from the hangar, one bot at a time, and cycle the bay lock on the way. With no crafter in a room they use the one in the hangar.

## Large reactor

Built. Two by two tiles and 45 MW, with the vessel in the middle, a walkway around it and doors on all four sides. The breaker panel is on a cabinet in front. Its heat of 28 MW takes about four radiator wings. The numbers are a first guess, in `modules/systems.toml`.

## Cabin lights and load

Built, in `src/brownout.rs`.

- The lights dim while a railgun, beam cutter or crafter draws its power, compared with what the reactors make.
- They flicker as the load nears the limit: reactors plus what the batteries can keep up for five seconds. So they also warn of batteries about to run out. The curve is very sharp. Below 95 % a flicker is rare, and near 100 % there are up to three a second. It never goes faster, since that can cause seizures.
- A room cut off from the trunk runs off its own battery and stays steady for whoever is in it.
- Once power networks are separate, each one gets its own brightness.

## Airlock pressure switch

Built, in airlocks and loading bays.

- Pumping out a full room takes 1.5 seconds, and so does filling it. Both are in `Settings`. It was 6 seconds before, and which to keep is still open.
- The air goes into a tank and comes back from it. The tank starts with one room of air and holds two.
- The pump needs power. Letting air in does not. If the tank runs out, life support does the rest.
- Life support leaves a room alone while it is pumped out.
- The switch refuses to run with the inner hatch open, or to fill with the outer hatch open. The hatches themselves are never locked.

## Suits

Built. The crew start without a suit, and suit racks are on the command deck, in airlocks and in the locker room. Each holds one suit, with its own color and oxygen. The locker room is a one-tile room with three racks and slots for foam and hull plates, meant to go between a ship and its airlock.

- Changing takes 5 seconds, next to the rack. Suits go back on an empty one, or on any if none is free.
- Ship controls do not work in a suit, so wearing one all the time is not an option. Hatches and tools work either way.
- A suit holds 4 minutes of oxygen. It fills up again where there is air, and faster beside an oxygen station.
- Below 0.1 atm without a suit, the player has 30 seconds. This is generous for testing.
- Blacking out restarts the scene for now.
- Outside repairs in a suit are allowed.

## Back slot

Built, in `src/pack.rs`. Besides two tools and an object in hand, the crew carry one thing on the back: a hull plate, a breaching charge, a door seal or emergency life support. 4 uses it. R with empty hands puts it away.

## Door seals

Built, in `src/seal.rs`. They close a doorway for good when the room behind it is lost, since its door goes with it.

- Worn on the back. 4 boards up the doorway in view from within 3 m, in 2 seconds.
- Airtight, and fills what is missing of the frame. It works on any doorway with a gap, also on outer hatches.
- G takes it down in 2 seconds. It can be used again if at least 80 % of it is left.
- Two on every ship. 250 in the shop, or 100 kg of metal in the crafter.
- Holding on with X keeps the crew from being moved by pressure at all, within 70 cm of a wall or standing on the floor.

## Heavy repairs

Built, in `src/weld.rs`. Foam only keeps the air in. The repair tool rebuilds what was there.

- The player holds the tool on the damage from within 2.5 m. It works inward from sound metal at 60 cells per second, so a hole from the default cutter takes about 20 seconds.
- It replaces foam as it goes, without letting air out, and clears the extra foam afterward.
- It uses a hull plate worn on the back, one cell for each it rebuilds. A plate is 2,496 cells, about two such holes. The cells fly from the plate into the hull.
- Progress stays when the player stops.
- Consoles and machinery come back. So does cut copper, which is free. `WIRE_USE` in the same file makes it use up wire instead.

Still open:

- Is fetching hull plates from storage fun? For now one is carried at a time. Other options are plate that slowly comes back at a workbench, or salvage from debris. The crafter now makes more out of iron.

## External devices

Exterior equipment now exists. It sits on small, medium and large hardpoints, and the pod it is mounted on feeds it power automatically. Still needed for this system:

- A data port at each mount, on the inside of the hull
- A stable ID that wiring and pairing can refer to. A part's ID is currently its place in the list, so removing one can change the others
- Separate handling for a mount that loses power, loses data or breaks off

## Code changes this implies

- **Power (`ship.rs`):** `Ship::inspect` picks one copper island as the bus. It needs to become one network per island, each with its own reactors, batteries, load and breaker.
- **Helm (`sim.rs`):** engines currently respond to the helm with no link between them. They will need one.
- **Screens (`hud.rs`, `trace.wgsl`):** there are four screens, one per console type, and every console of a type shows the same content. Pairing needs a screen per console, and a way to draw any RGB color.
- **Saves (`parts.rs`):** add lines for wires, device values and pairings. Older builds will reject files that contain them.

## Build order

1. Separate power networks
2. Diagnostics chain and the bridge status screen
3. Screens per console, with color
4. Data cables, passthroughs and pairing
5. Consoles as power port devices. The wall screens do not depend on the steps above and can come first

Life support that refills pods is done.

## Open questions

1. Is wiring done in the shipyard, in flight, or both? **Proposed:** both, starting in the shipyard.
2. Does a new ship work without any wiring? **Proposed:** yes. The helm and engines start wired, and the player can change it.
3. Airlock time: 1.5 or 6 seconds?
4. Should doors have data ports on all four sides? Left and right do not line up between rooms that are rolled differently. **Proposed:** yes.
5. Should the crew use up the air in a room? For now a sealed room lasts forever.
6. Should emergency life support drain all the time, or only while it fills a room, as now?
7. Do the two stock ships get these systems, or only yard-built ships? **Proposed:** yard-built only at first.
