# Nominal — Game Design Document

A first-person space roguelike about keeping a ship flying from the inside. Play solo or share the work with a crew.

You have enough power to brake or fire the railgun. The breaker is two compartments away, the gunner has lost comms, and the ship is still turning. Who leaves their station?

## The ship is the interface

Spend roughly 90% of play aboard a modular, destructible spacecraft. Float between controls in zero gravity. Trade, fight and salvage your way through a new route each run. When a section breaks away, its batteries, cargo and anyone aboard go with it.

## Everything has a place

As far as possible, everything aboard exists as a physical object. **Managing space is part of flying the ship.** The crew decides what fits, where to secure it and how to reach it when the ship takes damage.

- **Tools** take up room on a suit, in a locker or on a wall mount. If you leave the cutter in engineering, the next person who needs it has to go there or ask someone to bring it.
- **Ammunition** must be reloaded by hand. When point defense runs dry, a crew member has to fetch a fresh box, carry it to the mount and load it. Staging boxes beside the gun saves time but takes up space at the station.
- **Torpedoes** occupy full-length racks until the crew moves them into a launcher. A spare is only useful if it can fit through the hatches and around the corners between storage and the tube.
- **Cargo** competes with working space. An extra crate might fit in a passage but block a breaker, prevent a hatch from closing or cut off the fastest route to the airlock.

A manifest can tell you where an item is. Getting it into someone’s hands is still a job for the crew. Make grabbing, passing and securing objects easy so the challenge comes from planning the layout and responding under pressure.

## Two decisions drive the game

- **Moment to moment** — Where do I need to be, and what can I afford to leave unattended?
- **Across a run** — Which new capability is worth the space, mass, power, cooling and crew time it demands?

> **Design goal**
>
> By the end of a run, the crew should be able to point at a strange junction, a missing room or a scar on the hull and tell the story behind it.

## One shot before contact

An example of the intended combat loop. A loaded freighter meets a pirate patrol between stations.

### 1. Approach quietly

The pilot cuts external transmissions and retracts the radiators to reduce the ship’s signature. The freighter coasts toward cover. The temperature keeps climbing. The crew can expose the radiators now or spend fuel on evaporative cooling to stay quiet longer.

### 2. Take a hit

A round cuts the signal line to the stern. The drive still has local power, but the bridge can’t command it. A crew member pushes down the passage to start it by hand. Smoke is spreading through the same corridor. Closing the hatch buys time and cuts off the shortest route back.

### 3. Choose a response

- **Fire back** — Shed thrust, swing the turret onto the pirate and draw down the batteries for a railgun shot. Someone still needs to haul a fresh ammunition box to point defense and load it by hand.
- **Ram** — Spend the remaining thrust on an intercept. The bow takes the impact. A well-placed hit might separate the enemy’s drive, but the crew risks losing its own bridge.
- **Board** — Match velocity and breach by jetpack and charge, or launch a pod that foams the hole around itself. Fewer people remain aboard to fight the fire.
- **Break contact** — Vent the burning compartment once it’s clear, bring the radiators back online and run. Keeping the cargo may be worth more than winning the fight.

### 4. Live with the result

The pirate is disabled. A spare reactor is drifting away. The crew can recover it with the arm, send someone outside or leave before another patrol arrives. Taking it means unloading something else or accepting a slower ship.

> **Playtest question**
>
> Did the crew change its plan because of where people and equipment actually were?

## A workplace in zero gravity

Learning the ship is a player skill. A shortcut, a handhold or a spare extinguisher can matter as much as a better engine.

### Move with momentum

Float, roll and push off in any direction. Suit assistance helps you stop near a switch. Magnetic boots can anchor you to a surface. Under thrust, the crew feels a temporary “down” opposite the ship’s acceleration. A dedicated habitat could provide gravity of its own.

At the helm, thrust changes velocity and steering changes spin. The ship keeps rotating when you release the controls. Countersteer or spend power braking. Leaving the helm to fix a problem commits you to the motion you set up.

### Work from the room

Use high-resolution displays set into the voxel hardware. Touch a circuit row, pull a physical breaker or take the turret grips. Operate the cargo arm through a small camera monitor. Keep the player’s viewpoint inside the ship even when the work happens outside.

### Share the workload

In co-op, jobs follow whoever reaches the station. A pilot can hand off the helm and become the repair technician. Solo play gets limited automation for routine duties. A suggested first helper holds a heading while you leave the bridge. Deciding what to sacrifice stays with the player.

> **Visual direction (work in progress)**
>
> Shuttle-era switches, station handrails, dense equipment racks and luminous markings. Hard sunlight pours through a fresh breach. In a blackout, a tritium dial still tells you where to reach.

## How failures spread

A room can have power but no signal, air but no cooling, or a working console behind a sealed hatch. Each condition calls for a different response.

### What reaches each compartment

- **Electricity** — Route generation to circuits. Lights draw continuously. Engine startup and weapon fire create peaks. A physical battery in every module can bridge a severed feed until it drains or takes a hit. Plug powered tools into room outlets.
- **Air and fire** — Life support supplies oxygen, which spreads through open passages. Close hatches to contain a breach. Vent an empty room to starve a fire, carry in an extinguisher or invest in foam suppression and sprinklers.
- **Heat** — High-draw equipment heats its compartment. Radiators reject heat over time. Evaporative cooling buys an immediate reprieve at the cost of fuel that might be needed for the next leg.
- **Signal** — The internal network carries telemetry, remote commands, alarms and crew radio. If a link fails, a working device can still be operated locally. A silent display might mean the instrument is isolated.
- **Detectability** — External transmissions and exposed hot radiators make the ship easier to find. Going radio silent and storing heat can buy a closer approach. Internal comms and external broadcasts are separate controls.

### Repair is a physical decision

A laser removes local material. A saw separates a joint. Sealant adds a visible, temporary mass that can close a hole or brace a joint. It cannot replace a missing battery or splice a cable. The crew must decide whether to risk a permanent repair under fire or keep moving on a patch.

### Keep the emergency readable

Show load, reserve time and the likely effect of each switch at the station. Keep suit alerts brief. If the network drops out, local lights, gauges and alarms still give the crew evidence. Make it easy to grab a tool in zero gravity and hard to vent an occupied room by accident.

> **Rule for new systems**
>
> Give every failure a visible symptom, a local way to intervene and a reason to care about timing.

## Build a different ship each run

Choose a destination, make the crossing, respond to trouble and decide what deserves a place on board. The next refit should start an argument.

### The crossing is where play happens

Most time passes in transit. A randomly generated route mixes trade stops, mining opportunities, wrecks, pirate attacks and encounters with rebels. Crews use quieter legs to move ammunition, inspect damage and prepare for the next approach. Stations offer a chance to trade goods, swap modules and restock.

### Three starting ships

- **Freighter** — A large hold and manipulator arm make salvage and trade profitable. Weak defenses make a loaded return trip dangerous.
- **Patrol ship** — A dedicated boarding pod can punch through a hull and foam the breach. Limited cargo space makes the boarding party choose what to bring back.
- **Mining ship** — A shipbreaking laser cuts ore or separates valuable modules from a wreck. A long cut ties up power and cooling just when the crew might need to leave.

### Buy capabilities with consequences

Universal docking collars let a crew extend the hull like a train or branch it like a station. Placing the gun beside ammunition storage shortens reloads. It also puts both at risk from the same hit. A heavier battery extends reserve time but reduces acceleration at the same thrust.

A solar array and large battery avoid fuel purchases but rely on exposure and stored energy. A reactor gives sustained output at the cost of fuel, cooling and shielding. Even a premium thruster can force a redesign of the rest of the ship.

### Anything you carry is part of the build

The starter ship has an extinguisher in every room. A salvaged pod may arrive empty. Sell a spare suit, loot a better jetpack or carry explosive barrels for mining and combat. Every loose object occupies space and adds mass. Recover it by arm, tow or EVA, then find somewhere to stow it.

> **Progression test**
>
> Would two crews with the same credits and the same offer make different choices because of the ships they already have?

## Prototype and roadmap

Nominal 0.4.1 is a native flight and gunnery sandbox. The sections above describe the intended game.

### Implemented in the prototype

Move through a voxel ship in zero gravity, fly with inertial steering, switch circuits at physical panels and fire a turret at five stationary targets. The starboard T connects the gun pod to the main passage. A second layout adds a battery bay.

The standard bus supplies 10 MW against a 10 MW baseline. Firing adds 16 MW for 0.65 seconds. Batteries must deliver 10.4 MJ for that burst. Switching off the 5 MW drive beforehand reduces the shortfall to 7.15 MJ, but you lose the ability to brake.

The laser, collar saw and 45-second foam patch form a fixed tool set. Detached sections drift, spin, block suit movement and cast shadows in the full renderer. They do not yet operate as independent ships.

### Technical foundation

Rust with Bevy App and ECS, winit and wgpu. A fixed 60 Hz simulation owns 5 cm voxels. GPU rays traverse the same material grid used for cuts and collision. Screen detail is independent of voxel size. The full renderer adds indirect lighting and reflections.

### Proposed next playable test

Add one hostile ship, a point-defense mount that needs hand loading and a signal cable that can be severed. Run the same attack twice, first with ammunition in the hold and then with a box secured beside the mount. Compare reload times and watch whether the extra box gets in the way of repairs. Test whether a solo pilot can recover locally and whether a second player creates a meaningful division of labor.

> **Still open**
>
> Co-op networking, atmosphere, fires, heat, detection, physical tool storage, manual reloading, torpedo racks, loose cargo, trading, boarding and generated runs remain future work. The campaign objective, loss rules and persistence between runs are undecided.
