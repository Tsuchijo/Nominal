# Ship systems spec: power, data and life support

Draft for review. Pressure, leaks and airflow work on yard-built ships, in `src/pressure.rs` and `src/breach.rs`. Life support refills pods, in `src/life.rs`. Power networks, diagnostics, data and pairing are not started. Heat, radiators and exterior equipment are already in the game. Items marked **Proposed** are suggestions that still need a yes.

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
- Foam is airtight and permanent. It has to be sprayed around the edge of a hole, piles up into a rough patch, and runs out. Any hole can be closed, but wide ones take far more foam. Canisters refill it. Escaping air drags the spray along.

Leaks use fixed times instead of real flow rates. Pressure falls in a straight line from full to empty over the time shown.

| Breach | Time to empty a full pod | Proposed size, in 5 cm cells of open area |
| --- | --- | --- |
| Small | 60 s | Up to 16, about a 20 cm round hole |
| Medium | 10 s | 17 to 80, up to about 50 cm round |
| Large | 5 s | 81 to 1,599, big enough to fit through, including an open door |
| Missing wall | Instant | 1,600 or more, about two thirds of one wall |

Under these sizes the smallest cutter setting makes a small breach. A clean railgun hole and the largest cutter setting are both large.

All times, size limits and push strengths live together in one settings block, so they can be balanced without touching the rest of the code.

**Proposed** rules for combinations:

- Holes in the same pod add up, and the total picks the row.
- Pods joined by open hatches share air. The leak time is multiplied by the number of pods sharing, so closing hatches saves the rest of the ship but empties the leaking pod sooner.
- A missing wall empties only its own pod instantly. Pods open to it lose air as if they had a large breach.

Airflow:

- Air pushes the player toward the hole. The push grows with breach size and pressure, and weakens with distance.
- A missing wall leaves no air to keep pushing, so it gives one gust instead, about 7.5 m/s beside the hole and weaker farther away.
- The suit is about 52 cm across, so small and medium holes pull and pin but cannot eject. A large one can.
- **Proposed:** a player holding a station stays put. Letting go exposes them to the flow.
- Loose objects get the same push. Secured ones stay put.
- The ship is pushed the opposite way, from where the hole is, so a leak away from the center of mass also starts a spin. An open airlock does the same.
- That push is realistic for the amount of air lost. Emptying one room moves a Scout about 2 cm/s and turns it about 0.5 degrees per second. It grows with cabin pressure, so 1 atm would give five times as much. `thrust` in the settings block scales it.

## Life support

Built. It is a standard one-tile room with its own oxygen tank.

- One plant fills an empty pod in 20 seconds. Several pods share that output, so they fill more slowly.
- It draws ship fuel for the oxygen, about 3.4 kg per room. The cost is not meant to hurt. The urgent repair is the punishment.
- It keeps feeding pods that leak. That beats a small leak, but not a medium or large one.
- Each pod has a manual valve on the panel. Automatic shutoff could be a later upgrade.
- The panel warns of an O2 fault in any pod below 0.15 atm.
- If it is damaged, switched off, or out of power or fuel, it stops and an alarm trips. Air already aboard stays good.
- Players never place air lines. They come with docking.
- Pipes run along the ceiling of the ship, white with mint bands, and can be broken. Everything beyond the break is cut off unless there is another way around. The repair tool rebuilds them. Foam does not.
- Later: a small backup for one room, once equipment can be mounted indoors.

## Airlock pressure switch

Built, in airlocks and loading bays.

- Pumping out a full room takes 6 seconds, and so does filling it. Both are in `Settings`.
- The air goes into a tank and comes back from it. The tank starts with one room of air and holds two.
- The pump needs power. Letting air in does not. If the tank runs out, life support does the rest.
- Life support leaves a room alone while it is pumped out.
- The switch refuses to run with the inner hatch open, or to fill with the outer hatch open. The hatches themselves are never locked.

## Suits

Built. The crew start without a suit, and lockers are on the command deck, in airlocks and in the locker room. The locker room is a one-tile room with four suit lockers and slots for foam and hull plates, meant to go between a ship and its airlock.

- Changing takes 5 seconds, next to the locker.
- Ship controls do not work in a suit, so wearing one all the time is not an option. Hatches and tools work either way.
- Below 0.1 atm without a suit, the player has 30 seconds. This is generous for testing.
- Blacking out restarts the scene for now.
- Outside repairs in a suit are allowed.

## Heavy repairs

Built, in `src/weld.rs`. Foam only keeps the air in. The repair tool rebuilds what was there.

- The player holds the tool on the damage from within 2.5 m. It works inward from sound metal at 40 cells per second, so a hole from the default cutter takes about 30 seconds.
- It replaces foam as it goes, without letting air out, and clears the extra foam afterward.
- It uses a hull plate worn on the back, one cell for each it rebuilds. A plate is 2,496 cells, about two such holes. The cells fly from the plate into the hull.
- Progress stays when the player stops.
- Consoles and machinery come back. So does cut copper, which is free. `WIRE_USE` in the same file makes it use up wire instead.

Still open:

- Is fetching hull plates from storage fun? For now one is carried at a time. Other options are plate that slowly comes back at a workbench, or salvage from debris.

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
5. Life support that refills pods (done)

## Open questions

1. Is wiring done in the shipyard, in flight, or both? **Proposed:** both, starting in the shipyard.
2. Does a new ship work without any wiring? **Proposed:** yes. The helm and engines start wired, and the player can change it.
3. Should suits have limited oxygen? For now they are unlimited. Without one the player lasts 30 seconds in low air, then the scene restarts.
4. Do the two stock ships get these systems, or only yard-built ships? **Proposed:** yard-built only at first.
