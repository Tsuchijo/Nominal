# Nominal 0.4.1  /  Salvage

Unzip and open Nominal.app on a Metal-capable Mac running macOS 12 or newer. Both Apple silicon and Intel code are included. The app uses an ad hoc signature without Apple notarization. If macOS blocks the download, you can build the source locally with Rust and Xcode Command Line Tools. From the folder containing Cargo.toml run `cargo run --locked --release`. With rustup installed, `bash packaging/macos.sh` builds a universal app, and `bash packaging/macos.sh aarch64` a quicker one for Apple silicon only.

Click once to capture the mouse. The small mint cross marks your aim. Get within 2.2 m to operate a surface. Select **1** before touching equipment. Tools can cut right through a console.

## Mac startup diagnostics

This build opens the window before initializing the renderer. On Mac the default is 800 × 450 with direct lighting and primary debris rays. To try full indirect lighting, run `./Nominal.app/Contents/MacOS/Nominal 1120 --full` from the directory containing the app. A pipeline compilation error triggers a retry with the alternate lighting path.

If startup fails, in Finder press Command-Shift-G, enter `~/Library/Logs`, and look for Nominal.log. The nine games before it are Nominal-1.log to Nominal-9.log. On Windows they are in `%LOCALAPPDATA%\Nominal`, and on Linux in `~/.local/state/nominal`. Every ten seconds of play adds a line about how smoothly it runs, along with the worst stutters and what happens in the game. Times are in UTC, so the logs of two players can be compared. No data is sent automatically. If neither log appeared for this launch, open the macOS crash report and look for Exception Type and Termination Reason. Mention your macOS version and whether the machine is Intel or Apple silicon.

## The journey

A run takes you from system to system until you reach the last one. You can only jump to places that you have seen, and your sensors do not see far, so you cross each system in small jumps from one place to the next. Stations show you more of the map around them, fuel depots lie in between, and you earn the toll for the next gate on the way.

The game opens with the main menu. Up and down and Enter pick a line, or click it. Its keys work as well: H hosts a crew, J joins one, G opens the [gun range](#gun-range) and F10 quits. See [Working with a friend](#working-with-a-friend) for the crew.

A run begins with a choice of three ships, at the bottom of the menu. Press 1, 2 or 3, use left and right, or click one, and then Enter.

| Ship | What it carries |
| --- | --- |
| **SALVAGER** | Robot arm, beam cutter, salvage hangar and a railgun |
| **MILITARY SHIP** | Autocannon, chain gun, torpedo launcher and a railgun |
| **EXPLORER** | A large hangar, a drone, an autocannon and a frag cannon |

- **The system map** is the SYSTEM page of the [sensor station](#the-sensor-station): the star, its planets, and every gate, station, fuel depot, wreck, asteroid, comet and unknown signal that you have found. The symbols are explained in the lower right corner. Click a place and press Enter to go there next, and the screen at the helm marks the exit that leads to it: a ring that always faces you, with an arrow at the edge of the picture while it is out of view. There is nothing out there to see, it is only the direction. It is on the side where that place really is, so it moves when you pick another one.
- **What you see.** You can only jump to what has been in range of your sensors. Wherever you arrive, everything within 3 AU goes on the map, seen from above. Dock at a station and its beacons show everything within 5.8 AU. The mint line is the edge of what you have seen, and the dots are inside it. Stations and gates are outlined from the start, so you know which way to go, but you have to get close before you can jump there. From one station to the next there are always two or three other places in between. Everything you have seen stays on the map, and you can go back to it at any time for the full price. Of wrecks and the like nothing is left by then.
- **Finding your way.** Every system is laid out differently, but there are always at least two ways into a station, and ways across the middle. Some lead nowhere: what is at the end of those is usually worth more. Planets are on the map from the start, and they tell you where to look. Wrecks, asteroids and stations gather around them, a gas planet always has fuel beside it, and there are more asteroids in belts and at planets with rings.
- **The star.** No ship can go close by it. If it is in the way, the card of a place says so, and picking it plots a course around the star by way of places that you know.
- **Courses.** What one jump does not reach is dimmed. If you can fill up on the way, picking it plots a course by way of the depots and stations that you know, and the card says how many jumps and how much fuel that is. At each stop the next one is already set. Shift click (or G) adds another stop to the end of the course or takes one off. A gate that you add is always the last stop: you go through it as soon as you have flown into its wormhole.
- **The sector map** is the SECTOR page. It shows the systems that you have been to and the ones that the gates here lead to. Once you have found the right gate, pick one and press ENTER to plot a course through it. A system counts as explored once you have docked at a station in it. What there is in a system is unknown until you get there. O looks at the planets and stations of a system.
- **Systems** differ: single and double stars, giants, dwarfs, pulsars and a black hole, with planets of their own. What you see out of the ship is what is on the map, from where you are, so it changes with every jump.
- **Fuel.** A jump burns it by its length and the weight of the ship, and it costs the same every time. Each of the three ships begins with at least 30 t, which is good for about 12 AU, or less with a full hold. Once you have picked a place, a white mark on the fuel gauge shows how much that jump takes. It is red if you have less. Docking fills the tanks and charges you for it. If you cannot pay, you get enough on credit to reach the next fuel. Out there a tanker brings what is missing for a jump to anything that your sensors show, for three times the price.
- **Fuel depots** are tanks with a dock, at least one on the way from any station to the next. Fly in beside one and the clamps fill you up at the same price as a station. There is nothing else: no airbridge, no shop, no contracts, no free charge or cooling, and nobody who brings back the dead.
- **Contracts** are on the board at every station, with new ones each time you arrive: deliveries, bounties and jobs for the [mining guild](#the-mining-guild). Take as many as you like. Each one puts a red ring around a place on your map, close to the station that it is from, and never changes where you are going. Wrecks and asteroids need no contract: they are on the map, and every station buys what you bring back.
- **Stations** buy your scrap and sell supplies. Charge and cooling are free. Those at the warp gates also have a shipyard for parts and repairs. It shows what your order comes to before you place it, and pays back a share for old parts.
- **Warp gates** want a toll, which rises from system to system. Dock there and pick WARP on the board or on the map. That opens a wormhole in the great ring outside, and you can see the next system through it. Fly up to it with everybody seated and it takes you through. It shuts if somebody who is not strapped in gets close. There is no way back, so a task whose place is in this system fails when you go. The map and the helm warn you first.
- **In the way.** Raiders, patrols and scavengers can stop you on a jump, more often on a long one. You come out facing the place you were going to, with them in between and the exit 400 m out behind them. Raiders and patrols open fire if you make a run for it. You can turn back to somewhere else, but that exit is as far out, and the jump burns fuel again. While they are after you and within 500 m they jam the drive, so it takes 20 seconds to leave instead of 4. Do as they say, beat them, or hold out.
- **Dying.** With a friend, whoever dies stays dead until the ship docks at the next station, and sees through the other one's eyes until then. The run ends when nobody is left alive, or when the ship loses every bridge, engine or trunk hub for good.

Press F2 twice to give up and go back to the main menu. The prices are under `[journey]` in `balance.toml`.

## Try this first

You start in the hall of a space station, with your ship in the berth outside. Pick a wreck, fly out to it, take it apart, load as much as you can and sell it at the next station. Scrap pays by weight, and parts that still work pay a lot more. It is made for two, see [Working with a friend](#working-with-a-friend), but one person can do every job in turn.

1. **Look at the contracts.** These steps are for the SALVAGER. Labels point the way. The CONTRACTS office is on the left of the hall. See [Bounties](#bounties) and [Deliveries](#deliveries). You do not need one for a wreck.
2. **Look at the yard.** The SHIPYARD is across the hall, with a window on the berth. Click its desk to see the plans and change your ship, if you can pay for it. Every part has its price in the list. See [Shipyard](#shipyard).
3. **Go aboard.** Hatches start shut, so press G at each one. An AIRBRIDGE full of air reaches from the station's AIRLOCK to that of your ship whenever it is in the berth, so you can float across without a suit. Push the ship away from the helm and the bridge comes in first, unless somebody is in it. Once you have been 60 m away, the clamps take hold of you again when you come close below 12 m/s, and shut the doors that you left open to space. It works with every ship that has an airlock or a LOADING BAY, on any side. If the one it would use is wrecked it takes another, and if none is left you have to put on a suit and cross over outside.
4. **Pick a place and fly to the exit.** Sit down at the [sensor station](#the-sensor-station), click a wreck on the SYSTEM page and press Enter. Click the captain's chair to take the helm and push forward. The clamps let go. J locks onto the EXIT, a ring on the screen, 120 m out or more. Fly to it, and once everybody is seated at a console, with one of you at the helm, a countdown starts. Then the ship burns for the wreck and brakes hard at the other end. Standing up during the countdown calls it off.
5. **Come in close.** The bridge has no windows. You fly by six cameras on the hull: press 1 to 6 to put one on the large screen. Point with the mouse and the ship turns to face the mint ring, then stops. WASD, Space and C push it, and it keeps drifting until you push back. Center the wreck and press T to lock on. X then matches its speed and H keeps the nose on it. Stop about 20 m away. When you leave the helm the ship holds its position. See [Flying](#flying).
6. **Slice.** The WEAPONS STATION is in the room in front of the bridge, and it aims the BEAM CUTTER on the bow. Hold the button and sweep across the wreck to cut off a chunk. The cut trails a fast sweep, so hold the button until it catches up. It reaches 30 m. Point at something to see its name and price if it is worth saving, and cut around it.
7. **Bring it in.** The ARM STATION is next door, to starboard. It looks through a camera on the robot arm. WASD, Space and C move the gripper the way the picture faces, the mouse and Q and E turn it, and a click grabs whatever is within 2 m or lets it go. Heavy chunks move more slowly. It reaches about 16 m, and tells you when it is at full stretch. Carry the chunk into the hangar under the bridge and let go, and magnets in the floor take hold. The hangar mouth is 8 m wide and 5 m high, so cut to fit. The arm can also hold the wreck itself steady, or pull the ship along it.
8. **Break it down.** Put on a suit from a rack, then go down through the BAY LOCK under the bridge. It works like an airlock, with buttons on both sides. Tools are not on you: take a LASER CUTTER and a MOUNT SAW from the TOOL RACK on the starboard wall of the hangar. The saw takes equipment off a wreck, or off a chunk of it, in one piece. That goes for thrusters, radiators and cameras on the outside, and for reactors, consoles and the like inside its rooms: aim at one and hold the button for a second. The laser slices up the rest. Hold and sweep. It only cuts scrap, never your own ship. See [Tools](#tools). Aim at a part to see whether it still works. One that has lost more than a tenth of itself is ruined.
9. **Put it away.** With hands out (1), click a loose piece to take hold and click again to let go. This works anywhere, indoors or out. Heavy pieces are slow to get moving and slow to stop. Pieces up to 2.8 m go into the COMPACTOR at the back of the hangar: face it and click. It presses scrap into cubes of 1 t, which come out on its tray, and packs each working part into a green crate that keeps its price. Click a cube to pick it up, then click in one of the CARGO PENS along the hangar walls to stack it. Things go on top of each other, five high, and you always take the top one. When the tray is full the compactor waits. Cubes and crates are items like any other, so they go in every medium slot too, such as those of a CARGO RACK. SCRAP RACKS and the CARGO CAGE from the yard stack 27 each. Big pieces can stay on the hangar floor or on the SCRAP RACKS on the outside.
   Every other ship from the yard has a SALVAGE CAGE on the outside, and you can add one to any large mount. It is one tile, open in front and on top. Push a sawn-off piece of up to about 2.5 m in and let go, and its magnets hold on to it until you take it out in the buyer's bay at the station.

   An OXYGEN STATION, with two mint lamps, is on the back wall of the hangar under the upper door. Stay within 3 m of it and your suit fills up in a few seconds. It hangs off the air pipes, so a cut pipe between it and life support stops it.
10. **Go on and sell.** The top right shows what is secured so far. Pick a station on the SYSTEM page of the sensor station and fly to the exit marked WAY ON. What the ship holds comes along, and the rest of the wreck is given up. You can only sell at a station. Fly in beside the station, close to your BERTH, and the clamps do the rest. The ship is recharged and refuelled there. Then carry your scrap over to the open bay of the SCRAP BUYER, which is right by the mouth of your hangar. Throw cubes in and the magnets catch them and stack them in the pens. For a whole load take the CART that waits there: click it with empty hands to push it, which is easy since it has thrusters, bring it into your hangar and press R. It loads up to 24 cubes by itself. Push it back into the buyer's bay and sell, without unloading. R there unloads it, and in your hangar when there is nothing left to load. Large pieces can be pushed in and left on the deck. Click SELL at the terminal on the back wall. An indoor lock leads from there back to the hall, where new contracts are up.

| What it pays | |
| --- | --- |
| Scrap | 300 CR a tonne |
| A working part, cut free | Its full price, up to 30 000 CR for a large reactor |
| A working part still stuck in a lot of wreck | About a third of that |
| Ore from an asteroid | 600 CR a tonne for metal and 250 for ice. See [Asteroids](#asteroids). Rock pays nothing |
| A bounty | 12 000 or 16 000 CR once her crew is beaten, 30 000 CR for the HEAVY RAIDER |
| Gold from a raider's storeroom | 3000 CR a cube, four in a RAIDER and eight in a HEAVY RAIDER |
| Raiders who stopped you, beaten | 8000 or 10 000 CR |
| People brought to safety | 9000 CR |
| The pirates' home, cleared | 40 000 CR |
| A container delivered | 2200 to 5500 CR |

There can be 40 loose pieces at once. The visor warns you when it gets close to that. Then the smallest scraps are lost first, so compact them. Cubes do not count.

The hall is two decks high under a glass roof, with a gallery all around that you can float up to. The SUPPLY SHOP is on the left of the hall, past the contracts. Touch a line to buy one: foam, hull plates, door seals, metal for the crafter, ammunition, torpedoes, heavy shells, breaching and blasting charges, guns, tools and medical supplies. MORE at the bottom turns the page. What you buy waits in SUPPLY CRATES on the pens of the station's cargo bay, which is where the SCRAP BUYER is, right by the mouth of your hangar. There is no air there, so wear your suit.

A crate holds eight small things, or fewer larger ones: a set of plates counts for two, and a case or a cube fills one by itself. Click it to carry it, or have the CART take all of them at once with R. The buyer does not touch them. Look at a crate to see what is in it:

- With a crate in hand, press R in a room of your ship to put away all that fits on the shelves there. Cases and cubes go on the pens of a hangar as well. What is left stays in the crate, and an empty one folds up and is gone.
- Look at one that lies somewhere and press R to take the next thing out.
- Click it with something in hand to put that in. Crates are good for keeping things together, too.

Crates that you leave behind are sent on, and wait at the next station you come to.

## Shipyard

Click the desk in the station's SHIPYARD to see the plans of your ship and change them, or press **B** anywhere on the station to save the walk. Your ship has to be in its berth, with nobody in it and no scrap left aboard. The last bit in the compactor, too little for a cube, and the metal and ice in the crafter do not count. They go into the changed ship, or are sold if it has no such machine.

Every part shows its price in the list. The note at the top says what the order comes to, and under BILL what that is made up of: parts, supplies, repairs, fuel and work. Old parts count against new ones.

**Parts you salvaged go into your ship for free.** Bring them to the SHIPYARD BAY, which is open to space right above the bay of the SCRAP BUYER. Anything in working order that lies there, loose, in a crate or on the cart, is marked FREE in the list. What you do not use is kept for you. Stations between the gates have no shipyard, and so no bay for it either.

To begin with you are inspecting: every room in view has its name on it, and pointing at a room or a piece of equipment outlines it and lists its stats and what it is docked to. Click a room to look inside with the decks above cut away, and click again to step back. Picking a part from the list starts building, and **I** goes back to inspecting.

1. Pick a part from the list with the mouse or the up and down arrows. Click a heading to open it, or press **/** and type to search by name, group, size or description.
2. Hull modules dock at mint rings. Orange and mint striped rings are wide cargo ports. Two of them make a wide door, and one with an ordinary port makes an ordinary door. Equipment goes on hardpoints, marked by corner brackets on the hull. Every outside face has one, also where a door would be, as long as nothing is docked there. The same face takes one large item, two medium ones or four small ones, or a mix that fits side by side. It goes to the free place closest to the mouse. Only glass, outer doors, muzzles and exhausts have to stay clear. A face with something on it cannot dock. The part appears in place with a mint frame. An orange frame means it cannot go there, and the reason is shown at the bottom.
3. Click to place it. T rolls it about the port it docks with and R picks another of its ports, so any module can stand on end or lie on its side. Dock to a port on top of something to build upward. Right-click removes what is under the mouse. Z undoes.
4. Fit out the rooms from the INSIDE list, as described below.
5. Drag to orbit, use the wheel to zoom, and press V to slice the decks away and look inside.
6. Press Enter to order it. The bottom of the screen says what it costs, with repairs, fuel and supplies. It is waiting in the berth at once. Escape asks whether you want to leave, and then keeps the ship you had. You need a command deck, a reactor, an engine and a camera, all connected, and a way into every room. The panel on the right lists how hard the ship can push and turn each way, and marks the ways it cannot move.

### What is on the shelves

While inspecting, click a shelf, a pen or a rack to step up to it. The list then shows all that fits on it, with prices. Click a line to add one, and right-click it to take one off. You pay for what you add, and get part of the price back for what you take off. Click the ship to step back.

### Rooms and what goes in them

The ROOMS list has plain rooms: one tile, LONG, LARGE, ARMORED, with a SKYLIGHT, or a CARGO ROOM with wide doors. All of them are empty, with ports on every side they can have. What a room does is up to what you put in it, and you can mix as you like.

- Picking something from the INSIDE list cuts the top deck away. V goes down a deck. Point at a wall, the floor or the ceiling, and it stands there, or as close as it fits.
- REACTORS, LIFE SUPPORT, SUIT RACKS, the DEPOT and the consoles for weapons, drones and the arm stand upright against a wall. Point at the floor and they go to the nearest one. FUEL TANKS, BATTERY BANKS, SHELVES and CARGO STACKS go on any surface, and R turns them.
- Equipment in front of a doorway closes it, and there is a plain wall instead. The yard does not let you block a room so that nobody gets through, or order a ship with a room that has no way in.
- Racks, cages, cameras and floodlights from the other lists fit in rooms too.

The COMMAND DECK has the helm, sensors, bunks, lockers and shelves built in, and keeps 10 rooms in air. ENGINES have their own console, in the wall by the nozzle. The LARGE REACTOR, VIEWING ROOM, airlocks, hangars and DRONE BAY also come complete. Ships saved with the older rooms, such as a REACTOR with a room of its own, still load and work.

A hangar is open to space, so its doors only dock to rooms that can be pumped out, such as a BAY LOCK. A hangar has places inside as well, marked by orange brackets on its walls, floor and ceiling. It comes with nothing but an OXYGEN STATION. A COMPACTOR, a BAY CRAFTER, CARGO PENS, TOOL RACKS, CARGO RACKS, OUTSIDE LOCKERS, FLOODLIGHTS and cameras fit there. Point through the open front, or press V to cut the decks above away and point at the wall.

Press N to step through the example ships:

- **SALVAGE TUG**: a hangar with a compactor, a crafter and an [ice refinery](#the-ice-refinery), and a robot arm. For wrecks and asteroids.
- **GUNSHIP**: four guns and two weapons stations. For bounties.
- **DRONE SHIP**: two guns and two drones.
- **FREIGHTER**: a robot arm over a hangar 12 m long, with four engines to move it all. For deliveries. Its bay has no compactor.

A ship for salvage needs a hangar with a BAY LOCK and a COMPACTOR, a ROBOT ARM on the hull and an ARM STATION in some room to work it from. Those and the scrap racks are in the parts list.

Every module has stats, shown on the right. Press G to give the ship and the whole parts list stats from a new production run. Each number shows how far it is from the factory value, green for better and orange for worse. F goes back to factory stats. The run is saved with the ship.

Ships can be up to 7 tiles wide, 7 high and 8 long, including equipment. A tile is 3.2 m. Every connection has a hatch, a collar and a copper trunk. Loops of hallway keep the power on after a single cut. A gun will not fire while your own ship is in its way.

Modules are plain data files. See [modules/README.md](modules/README.md) to add your own.

### Working with a friend

Two people can crew one ship, over the internet or on the same Wi-Fi or Ethernet network. Both need the same build of the game and the same kind of Mac, so the easiest way is to build the app once and give your friend a copy.

1. In the main menu, one presses **H** to host and gets a code like K7QM-2XPD-9RTA after a few seconds. Press C to copy it, and send it to your friend or read it out.
2. The other presses **J** to join, types the code or pastes it with Command V, and presses Enter. On the same network J is enough, and the guest finds the host by itself. Escape gives up. A code works for as long as the host waits, and the next time there is a new one.
3. You both fly the ship that the host picks. The host presses Enter to begin.
4. You start side by side on the station. Either of you can chart the course, and change the ship at the desk while the other goes on with something else. Anyone can do anything, one person to a seat. A good split is one at the helm and then the beam, and the other on the arm, with both in suits once there is something in the hangar.
5. A piece is held by one person at a time. Taking hold of it takes it from the other, or from the arm.
6. The ship only leaves when both of you are aboard and seated.
7. Press F2 twice to end the shift. That goes for both of you.

The game does not pause. Escape frees the mouse while everything goes on, and so does switching to another program. Neither of you ever waits for the other's computer. If your friend's stalls, you play on, and theirs catches up afterwards. A guest who hears nothing from the host can still look and move around, but the ship and everything else stand still until the host is back. After 10 seconds without a word the shift is over.

Online games go straight from one computer to the other if the two networks allow it, and through a relay if they do not. Both find each other through public servers of the [iroh](https://www.iroh.computer) project, which get to see your internet addresses but not what is sent, since that is encrypted. Only the ship design and the controls are sent. Whoever has the code can join, so give it to nobody else. Pressing H is what goes online. If there is no internet, playing on the same network still works, on TCP port 47610, with the host announcing itself on UDP port 47611.

The first time, macOS may ask whether Nominal may find devices on your local network and accept incoming connections. Allow both, or change it later in System Settings under Privacy & Security, Local Network, and under Network, Firewall. Guest networks often keep computers apart, and then the code helps.

`--host` or `--join [CODE OR ADDRESS]` opens the game already doing that, and `--ready` begins as soon as the other side is there.

### Keeping it flying

These rules apply to ships from the yard. The stock ship flies as before.

- **Fuel** Engines, thrusters and evaporators share every connected tank. Flying and fighting take little of it: most ships can push flat out for over half an hour. Jumps are what it is for. Fuel has mass, so a full ship is slower. Losing a tank loses what was in it.
- **Engines** An engine pushes away from its nozzle, and can face any way. Anything that does not push through the center of mass also turns the ship, harder the farther out it is. The flight computer combines engines, thrusters and flywheels to do what you ask and cancels unwanted spin when it can. Point at an engine or thruster in the shipyard to see what it gives. Up to eight engines, with a breaker for each direction.
- **Thrusters** An RCS cluster pushes both ways along the surface it sits on. The helm has flywheels that turn the ship slowly without fuel.
- **Heat** Reactors, engines, thrusters and guns heat up, and coolant carries heat to the radiators. Radiators glow and work better when hot. Anything above 120 °C shuts down until it cools to 95 °C. An evaporator burns fuel for extra cooling and starts switched off.
- **Being seen** Ships are found by their heat. Working radiators on hot coolant, busy reactors, engines at thrust and guns with power all make yours show from farther away: about 500 m in normal use, far more in a fight, and only 100 m with the main breaker off. The helm shows the distance, and so does a red ring on the TACTICAL page. With the breaker off the radiators keep the heat in, so nobody sees it, but it does not get any cooler either. It goes both ways. Hostile crews lie in wait with cold engines and guns, and show up once they have seen you and start them. Lose them, and they go to where you were last headed and look for 40 seconds.
- **Starting up** Nothing works the moment you switch it on. Engines take 8 seconds, chain guns and point defense 6, cannons and torpedoes 8, a pulse laser 10, railguns and beams 12, and the helm with its sensors 4. The panel shows how far along each is. Without power all of that is lost again within 6 seconds, so a tripped breaker costs less the sooner you reset it.
- **Toughness** Tough modules take shallower and narrower cuts. Armor protects the hull below: an ARMOR SLAB covers a whole face, and an ARMOR PLATE or ARMOR TILE what is left beside other equipment. Pieces of any size that lie next to each other grow together, also around the edges of the hull.
- **Power ports** The command deck has one on the front of its lockers. Any other POWER PORT goes on any inner wall of a plain room, and on the side walls of others, where there is space and no door. Press V to cut the decks away and point at the wall. EMERGENCY LIFE SUPPORT runs off them. A thin copper wire runs from it to the trunk of the room. Cut that and the port is dead until the REPAIR TOOL mends it. Look at a port to see whether it is live.
- **Power** Reactors come in four sizes, from 6 to 45 MW, and need no fuel. The smaller three go inside a room. The LARGE REACTOR takes two by two tiles, with the vessel in the middle, a walkway around it and doors on every side. It needs a lot of radiators. Solar wings work only when they face the sun. Each kind of equipment has its own switch on the breaker panel: green while it has power, amber when it is on but gets none, and dark when it is off. The MAIN BREAKER is the lever beside the panel, and cuts everything.
- **Reactor screen** It shows a graph of the last minute: a colored column per second for what each kind of equipment drew, a bold line for all of it together, and a dashed one for the most that the ship makes. The line above the bottom says what to do next. The tabs along the bottom lead to the circuits. The top then shows the load, the temperature of the hottest reactor and the charge of all batteries, and below is every circuit with what it takes. Touching a line works its switch.
- **Breakers** A reactor has places for a certain number of circuits: 8 on the compact one, 10 on the standard one, 15 on the heavy one and 18 on the large one. The shipyard shows how many are taken, and a ship that needs more than it has cannot fly until you add a reactor. Reactors feed one grid, and each circuit has its switch on one of their panels. The places left over have a cover that says SPARE. The screen of any reactor has a page for every panel, so you can work all of them from there, and all screens show the same page.
- **Engine screen** The top shows how much fuel is left, as a share of the tanks and in tonnes, and how fast it burns. Below are the switches of the engine, the power it takes and makes, and how many kilograms a second the engines, thrusters, evaporators and life support burn. Then how long the fuel lasts at this rate and at full thrust, and what the next jump takes once you have picked a place. The bottom line says what is wrong.
- **Drive power** Engines take power for the 8 seconds they need to start, and none after that. While they push they feed the ship, up to 9 MW each for the largest at full thrust, and the panel shows it with a plus sign. They make nothing while they idle. An engine without power goes cold in 6 seconds, and has to start again.

### Flying

The flight computer does the countersteering. It turns the ship to where you point and brakes in time to stop there, using whatever engines, thrusters and flywheels are left, so heavy or damaged ships take longer. Movement is still yours: let go of W and the ship coasts.

| At the helm | |
| --- | --- |
| Mint ring | Where the nose is going |
| Green circle with ticks | Where the ship is drifting |
| Pink circle with a cross | The opposite. Push that way to slow down |
| Orange brackets, or an arrow at the edge | What you are locked onto |

- **T** locks onto what is in the middle of the view: a ship, a torpedo, wreckage or lost freight. T again lets go. Speed is then shown relative to it. Something that your own arm holds comes along with the ship, so neither the autopilot nor the nose follows it.
- **X** holds back all drift you are not asking for, so you end up matching the lock, or stopped if there is none. You can keep steering.
- **Z** does the same all the time, but gently.
- **1 to 6** choose the camera on the large screen, and a click moves to the next. The controls follow the picture: with the starboard camera up, the mouse swings the starboard side around and W pushes the ship to starboard.
- **H** keeps the nose on the lock, even after you leave the helm. With another camera up it keeps that side on the lock instead, which is how to hold a broadside. Moving the mouse takes over again.
- **R** switches to free spin, where the mouse adds spin that nothing removes.
- **Shift** or the wheel zooms in. The mouse slows down to match, so a zoomed view steers in small, precise steps. The gun cameras, the torpedo camera and your visor zoom the same way. Taking or leaving a station resets it.
- Leaving the helm holds the heading, except in free spin. If guidance loses power you are left with free spin too.

### Ramming

Ships that meet at less than 5 m/s only bump. Faster than that they tear into each other, and each loses more the softer it is where they touch. Armor helps, and so does speed: twice as fast goes about four times as deep. Tanks, ammunition and people in the way come to harm. Ramming a ship that is at peace with you is an attack, but not if it was the one that flew into you. A station does not give way, so it is your own ship that breaks.

The RAMMING PROW, under DEFENSE in the yard, goes on any large hardpoint outside. It tears much wider holes and spares your own ship most of the harm and the blow. Point it where you are going. It also cracks asteroids open.

### The command deck

Every new ship is built around one, two tiles wide and three long. It is meant to sit in the middle, with ports on every side: one in front, two aft, two to port, one to starboard, and two each above and below. The captain sits in front, at a wall of seven screens. The large one also shows speed, fuel, coolant, power and whether the drive is on. The sensor station is on the starboard wall. Walk up to the glass and click to take the seat.

### The sensor station

Sit down and the mouse moves a cursor on its glass, with the room around you still in view. The four pages all work like the shipyard: click to select, drag to turn the view, and scroll to zoom. What you can do with the thing you picked is on a card beside it, with a key for each. The tabs or 1 to 4 change the page, the arrows go from one thing to the next, R resets the view, and Esc goes back or stands up. Hold Alt to look around the room and click the keys of the keypad, or tap it to keep looking until you tap it again. Whoever else is in the room sees the same page on the glass. The trackball and the keypad below it work on foot.

- **SYSTEM** and **SECTOR** The [maps](#the-journey). A [call](#people-and-tasks) or contract has a red ring, and X on its card takes a call off the map. OBJECTIVES on the right lists what you have agreed to do. Click one to read what it is about, how far along it is and what would spoil it.
- **TACTICAL** The ship and everything around it, as it is out there. The rings are 250 m, 500 m, 1 km and 2 km away. Lines lead from each contact to the plane of the ship. The sensors sweep out to 2 km by themselves. Enter locks the ship onto what you picked.

  I scans the hull of a ship. That takes 3 to 7 seconds, depending on how far away it is, and V cuts away the near half. The head count is always there. The rest takes sensors, which are under SENSORS in the shipyard and go on the outside of the hull:
  - A **life sensor** (small) shows where people are. It also outlines them through walls on the large screen at the helm and the guns. Hostile ones are red.
  - A **system sensor** (medium) finds the weapons, the most valuable parts and what they would fetch, the ways in, and whether those are locked. Nothing else can tell whether a part over there is online, starting, offline or broken. Once the scan is done, the guns, engines, reactors and helm of that ship have brackets on the large screen at your guns, dim for those without power. Pick a part and press Enter to mark it, and the gunners see it in red with its name.
  - A **defense sensor** (small) shows gunners what point defense covers. On the large screen at the guns, yellow lines go around the cone that each turret can hit, out to 120 m. Turrets that are switched off or empty have none. A gap in the lines is where its own hull is in the way, so a torpedo gets through there. The lines get brighter while the turret is locking onto a torpedo, and turn red once it can fire. The hull scan says when you are in reach of it yourself.
- **LIFE SUPPORT** The rooms of the ship. Those in trouble are red and say why. Pick one to see its air and temperature, to turn its oxygen valve, or to vent it.

When somebody calls on the radio it shows up at the top left of every page. C answers, and the numbers pick what you say. A hologram shows who is speaking, the same person that you would meet aboard, and only static in their shape until you answer. Their words come up letter by letter, but you can answer before they are done. Everyone else sees the hologram on the screen and what the caller says, but not the answers. In a suit the hologram is also on the visor, beside the words, until a few seconds after they have spoken.

What you found stays up to date for as long as the ship is within 2 km. Sensors need power, and can be shot off.

"Vent to space" empties a room in about 8 seconds and keeps it empty until you stop it. It puts out fires, and is just as bad for anyone inside without a suit. Air from rooms with an open door between goes too. It asks for a second press. It needs a whole air pipe to the room. In an airlock the same button works the pump, which keeps the air. A room that is cut off from the copper trunk does not answer.

### Locked doors

A locked door has an orange strip instead of a mint one. It opens with G for the crew it knows, and shuts itself 4 seconds after they have gone. Doors on your own ship start unlocked. Hostile ships lock every door, outside and in. There are three ways past a lock that is not yours:

- **Break it.** A breaching charge does, and so does cutting or shooting away enough of the door. The window is not part of the lock, but you fit through it.
- **Cut its power.** A lock lets go when the rooms on both sides have none.
- **Take the doors over.** Take the seat at the ship's own sensor station and press Enter twice. They then open for you, and the locked ones no longer open for its crew.

The bunks and lockers are aft, along with the two aft doors. The ship's tools start out in the lockers on the port side. Press F at a bunk to change your look: a fox, a cat, a synth, a weasel or a telly, the color and shade of your fur or scales, your hair or crest, your eyes or screen, something on your face such as an eyepatch or glasses, a hat, something around your neck, an outfit such as a LAB COAT or a BOMBER JACKET, and your suit. W and S pick a line, A and D change it, R picks everything at random and F is done. Outfits go under a space suit. A synth can also pick the metal of its skull, shoulders and knees, and a telly its paint, its aerial and the case of its set. The game remembers it. Everybody else you meet, on stations, on missions and among raiders, is one of the five as well, and somebody with a name always looks the same.

A SYNTH is a lizard that is partly machine, with screens for eyes on both sides of its head and a band that joins them. It plays by other rules:

- It does not breathe. It runs on a battery of five minutes, shown on the visor, that charges in about 20 seconds in any room with power, and beside an oxygen station that has some. It only runs down away from your ship: outside, and aboard others without power. Empty, it has 30 seconds left.
- Open space hurts it as much as anybody, so it needs a suit out there. The suit leaves its head free, and does not protect it from bullets. A suit from any rack will do.

A TELLY is a robot with a television for a head, and shows on it how it feels: it smiles, blinks, squints at its work, and has a wave for a mouth when it speaks. It beams when money comes in, scowls or winces in a fight, puts up a warning in a room with fire or a leak, and a battery when its own is low. Left alone for a while, it goes over to a screen saver. It runs on a battery and wears a suit by the same rules as a synth.

Ships saved with the older one-tile bridge still load and fly. They have no radar and look out through their own screen, so they need no cameras. Ships saved with a command deck before there were cameras need at least one added in the yard before they can fly.

### Cameras

The helm shows up to six cameras, from the CAMERAS group in the yard. A CAMERA looks along the hull it stands on, and T turns it. A CAMERA DOME looks straight out. Those that face forward get the first number keys. They sit outside in armored housings, which take a couple of seconds of steady chain gun fire. After that the screen shows NO SIGNAL, and the others go on working. The repair tool can rebuild one. Put them where the ship does not block the view, and one on each side you want to fight from.

Cameras inside a hangar come first at the arm station, right after the one on the arm. The helm shows them only if it has screens to spare. A ship can have ten cameras in all.

### Viewing room

A VIEWING ROOM takes two by two tiles. It has six seats in two rows, all facing the front, and a screen on every wall that has no door in it. The front never has a door, so there is always a large screen there. The DRONE SHIP has one aft on the starboard side.

- **Look at a seat and click** to strap in. The ship can then turn and accelerate as hard as it likes without throwing you around. The mouse looks around, the wheel zooms and **F** gets up. The seats count when everybody has to be strapped in for a trip.
- **Look at a screen and click** for the next picture, or right click for the one before. This works from the seats and on foot with empty hands. Strapped in, **1 to 6** pick a hull camera directly. Screens can show every camera on the hull, the pages of the sensor station, the robot arm, the weapons and the drones.
- **R** joins two screens side by side into a double one, with the picture you are looking at, and splits them again. A screen next to a door stays single.

Each screen can have another page of the sensor station up, whichever one is open there. They are only for looking at.

Everybody in the room sees the same screens. They run off the box below the front one, and go dark without it or without power.

### Drones

A DRONE BAY holds one drone, and a DRONE CONTROL room flies them all. Each takes one tile. The DRONE SHIP has two bays. The whole bay is an airlock, and you get past the drone above it.

| At the drone desk | |
| --- | --- |
| **R** | Shuts the doors of the bay, pumps it out and opens it to space. Again to shut it and let the air back in. It refuses while someone is in there without a suit |
| **G** | Lets the drone go, and docks it again from within 3 m of a free cradle. The screen marks the nearest one, brighter once it is near enough |
| **WASD, Space, C, mouse, Q, E** | Fly. It keeps up with the nearer ship by itself, so letting go of everything stops it beside that. **X** stops it too |
| **Right click** | Next tool: left mount, right mount, manipulator |
| **Click** | Use it. The manipulator grabs loose pieces and lets go of them |
| **1 to 6** | Another drone. The one you leave holds its position |

A drone has two mounts, for anything you could carry on your belt or for a breaching charge, and a manipulator in between. In the bay, look at a mount and press **R** to fit the tool in your hand or the charge on your back. With empty hands R takes off what is there. Hold a rounds box or a foam canister up to a drone to load it, and give one with a repair tool a hull plate from your back.

The manipulator and thrusters move pieces of several tonnes, far more than a person can, though less than the robot arm. A laser cutter on a drone reaches 6 m and burns twice as deep as one in the hand, which helps on asteroids. A drone also fits through the hole that a breaching charge makes.

The battery lasts 15 minutes, and charges in one in the cradle while the bay has power. Drones reach 2 km from the ship. They take damage cell by cell, like a ship. Each thruster, the camera, the battery, the mounts, the manipulator and the copper brain in the middle fail when too much of them is gone. The repair tool and a hull plate put everything back. The station replaces lost drones when you dock.

### Repair bots

REPAIR BOTS is a station that goes on a wall of a plain room, under INSIDE in the yard. All example ships but the RAIDER come with one. Three small bots live in it. They come out by themselves when the ship is damaged. Leaks come first: a bot takes a foam canister off a shelf and seals them, and none of them welds until that is done. Without foam they weld right away. Then they weld with hull plates, wiring before the rest, and take away foam that is no longer needed. Holes in the doors of airlocks are no different. What is left goes back on a shelf. They open doors on their way and shut them again. They listen to the wireless ROUTER on top of their station, which does not take much damage. Without it they are offline and stay where they are, until somebody mends it with the REPAIR TOOL.

They also load the guns. A bot takes a case that fits off a shelf, or out of a crate, and puts it into the gun that has the least left, as long as all of it fits. Shell cases fill a gun up, so those go in once it is down to a quarter, or half for point defense, which also comes first among equals. Ammo boxes go before shells, since fewer guns take them. While the ship is damaged one of them does this and the others mend. Leaks come before guns. RELOAD GUNS turns it off.

Whatever hurts people also hurts them: shots, shrapnel, blasts and fire. They keep away from flames and leave damage next to a fire until it is out, and raiders shoot at them when nobody else is in sight. One that is hit gets mended in its bay. One that is destroyed drops what it had and leaves a wreck behind. Its station builds a new one in 30 seconds, one after another, out of 0.25 t of scrap each. A station begins with enough for two. After that the bots that are left bring a SCRAP CUBE from a shelf, a pen or the compactor. If none is left, carry one to the station and click. One cube is enough for about four.

Touch a row of the screen to change a setting: whether they come out by themselves, seal leaks, weld, do wires first and go into rooms without air, and how many canisters and plates they leave on the shelves for you. With CRAFT FOR DEPOT allowed they keep up the stock that the depot asks for, of anything a crafter can make. It is off to begin with, and the depot has the same switch. They have a crafter in a room make what is missing and carry it over, as long as there is metal and ice in it and room on the shelves. If it runs out, they go to the hangar and bring metal or ice cubes from the pens, the compactor or a shelf to the nearest crafter. Gold and crates stay where they are. Without a crafter in a room they use the one in the hangar. AIRLESS ROOMS has to be on for this. The yellow row calls them back or sends them out by hand. Below that is what each one is doing. What is left in store is at the top while nothing is damaged. They never open a door between air and open space. They go through a door with a yellow light, but not from a room with air through one with a red light. Instead they go outside and mend the room from there.

On an outside wall each bay of the station has a FLAP behind it, in an orange frame on the hull. A bot leaves through that, without losing any air or keeping an airlock busy, so all three can be outside at once. It holds on to the hull with magnets and drags its foam or plate behind it. That way they also mend what cannot be reached from a room, such as engines, thrusters and the outside of a hangar. A hangar counts as outside too: they fly in through its mouth, load guns, fetch things there and come back the same way, and the bay lock stays free for you. All example ships with a station have flaps. In the yard, put the station on a wall with nothing but space behind it.

Without flaps, or if the mouth of the hangar is blocked, one bot at a time takes an airlock, or the bay lock into a hangar. Only on a ship without flaps and without an airlock that works do they use such a door, and only if nobody is in the rooms on this side of it. Next to a leak they shut each door behind them right away. On the way through the bay lock they shut it, pump it out and fill it again, and wait while somebody is in it. They stay out of airlocks that are pumped out or open. AIRLESS ROOMS has to be on for trips outside as well. A room that is gone altogether is up to you. Without power at the station they stop where they are.

### Spin

You and loose objects float freely. When the ship turns, the hull moves around you, and it feels like being thrown outward. The suit jets can keep up with about 0.7 g. Past that you end up against the outer wall. The visor shows how hard the spin pulls where you are. Hold X near a surface to hang on, up to 3 g.

Indoors, a steady pull of 0.1 g or more becomes gravity. Your view turns until your feet point outward, WASD walks along whatever is now the floor, Space jumps and C crouches. Keep holding Space to add the jets. A long ship spinning end over end becomes two towers, with the bow and stern at the bottom, so close hatches to stop a fall and hold X with WASD to climb. To set it up, press R at the helm for free spin, get the ship turning with the mouse and leave with F. The pull is stronger farther from the middle.

On yard ships in free spin a working helm holds a fast spin on a steady axis, with a short RCS burst to line it up and then flywheels alone. Without power most ships flip over when spun nose over tail. With assist off (Z) the suit does not follow the ship at all, so your view stays fixed on the stars. Nothing ties you to the ship, so you can go as far as your oxygen lasts.

Outside, assist keeps you close: the jets stop at 2.4 m/s past the nearest ship, or 4.9 m/s with Shift, and bring you to rest when you let go. With assist off they have no top speed. You get faster for as long as you push, and go on until you push the other way or hold X. The visor shows your speed past the nearest ship, and warns you when X can no longer stop you in front of a hull. Beyond 20 m a mark on the visor shows the way back.

Ships turn about their center of mass, which shifts as fuel burns and pieces come off. A lopsided ship tumbles.

### Air and foam

Holes in the hull let the air out, and pull you and anything loose toward them. The ship drifts and turns slightly the other way. Small ones take three minutes to empty a room, medium ones 45 seconds and large ones 15. A missing wall takes no time at all, and can throw you out. Rooms joined by open hatches share their air, so close hatches with G to save the rest.

With a FOAM SPRAYER in hand, hold the mouse button to spray foam. It sticks to the edge of a hole, even if you are about half a metre off, and swells into lumps that pile up over the gap and the wall around it. A patch stays until you cut it out. You can spray straight at a hole up to about 1 m across. Work around the rim of a larger one, since there is nothing to catch foam in the middle. Any hole can be closed, but wide ones take far more foam. Escaping air drags the spray along, and foam that misses shrivels up. It works on doors that are shut and their windows as well, where the patch stays flat and moves with the door, and in a doorway that has lost its door. A full sprayer holds 240 globs, and so does a foam canister. To refill the sprayer on your belt or in your hand, right click a canister in an airlock or storage room. What does not fit stays in the canister.

The command deck keeps the air in up to 10 rooms, itself included, and makes the oxygen from fuel, which costs next to nothing. The nearest rooms come first. A LIFE SUPPORT console in any room adds 16 more, and has a panel with a valve for every room. The yard shows how many rooms there are and how many have air. The panel marks rooms that are too many SHORT. They start full, but nothing refills them. Hangars do not count.

Life support fills one empty room in about 20 seconds, or several more slowly, and in a single room keeps up with a small or medium leak but not a large one. White air pipes with mint bands run along the ceiling of the ship from room to room, as the copper trunk does along the floor, and pass through every docked door frame. They come with docking. In every room but the SHAFT a grille under the pipe lets it out. A broken pipe cuts off every room beyond it unless there is another way around, and the panel marks those rooms CUT. The repair tool rebuilds pipes, but foam does not. Touch a room on its panel to open or shut that valve. The panel marks rooms with too little oxygen, and an alarm shows on the visor if life support is damaged, switched off or out of power or fuel.

You can wear one piece of equipment, in a suit or not. **7** takes it off, or puts on the one in your hand. Everybody starts with a GRAPPLE, and the SUPPLY SHOP sells all three:

- **GRAPPLE** H shoots its hook the way you look, up to 50 m, at a hull, a station, a loose piece or a loose item. The line pulls both ends together, and the lighter one moves more: you go to a hull, something small comes to you, and with an asteroid of your own weight you meet halfway. An item ends up in your free hand. Otherwise it holds you there until you press a key to move, even against the air rushing out of a breach. H lets go of it at any time.
- **THRUSTER PACK** Stronger and faster suit jets.
- **EXOSKELETON** Pushes and carries big scrap and ore with four times the strength, and what you carry no longer slows you down.

You start without a suit. Suits hang on racks, one to each, on the command deck, in airlocks and wherever you put SUIT RACKS. Click one to put it on, and an empty rack to hang yours up, which takes 5 seconds either way. They start out orange, and have your color once you hang them up. The oxygen left in a suit stays with it. If every rack aboard is taken, you can hang yours on any of them. The station replaces suits that were lost. Ship controls do not work in a suit, but tools do. Without a suit you last 30 seconds where there is no air, then die, and are back once your friend docks at the next station. Getting back into air restores your breath. A suit holds four minutes of oxygen, shown on the visor. It is used only where there is no air to breathe, and refills in about ten seconds where there is. When it runs out you have the same 30 seconds.

The cabin lights show how the power is doing. They dim while a railgun, laser or crafter draws its power, and flicker when the load nears all that the reactors and batteries can deliver. That is rare below 95 % and constant just before the breaker trips.

Every room has a red emergency light. All of them flash during a fire, when the main breaker trips or when life support goes down, and a single one when its room leaks or runs low on air. They need no power, but can be shot away.

The light above the window of every door shows how the air is on the other side: green is good, yellow is low but you can still breathe it, and red is critical, which goes for open space as well.

Airlocks and loading bays have a pressure switch in the corner by the inner hatch, and another outside each of the hatches, so you can get a lock ready before you reach it. The lever, with an arm on either side of the box, points at AIR or VACUUM. Click it to pump the air out, and again to let it back in. Each takes a second and a half. Click partway through to turn it around. Both hatches need to be shut first, though the outer one can stay open while the air is out. The rim of each switch shows from afar what is behind it: blue for air, orange for none. While the air rushes in or out it fogs up for a moment, and is clear again once the pressure has settled. A room that leaks fogs up as well, and the haze thins out as the pressure falls. Outside, a jet of mist shows where the air gets out. Nothing stops you from opening the outer hatch at full pressure. It flies open, the lock is empty in less than half a second, and whoever is inside goes out with the air at about 9 m/s. Somebody in front of it is blown away too. Hold X within reach of a wall, or on your feet, and no rush of air can move you.

Foam only keeps the air in. To rebuild what was there, take a REPAIR TOOL in hand, stay within 2.5 m and hold the mouse button on the damage. It works inward from sound metal, replaces foam as it goes and brings back consoles, machinery, air pipes and cut copper. Copper is free. Structure comes off a HULL PLATE, which you wear on your back. While you work it hangs beside you, and its cells fly over and become the ship one by one. A hole 90 cm across takes about 20 seconds and half a plate. Take another from a shelf when it is used up.

To cross a room without your jets, hold X at a wall, look where you want to go and press Space. You drift in a straight line until you touch something, press a move key or press X again. In spin gravity Space jumps instead.

### Door seals

When a whole room is gone there is no door left to shut. Take a DOOR SEAL from a shelf onto your back, look at the doorway from within 3 m and press 4. It takes 2 seconds to board it up, and the seal is airtight, even if part of the frame is missing. Hold X meanwhile so that the air does not take you along. Nobody may stand in the doorway. A seal stays until someone presses G at it, which takes another 2 seconds and gives it back, or cuts through it. Every ship leaves port with two. The supply shop sells more, and the crafter makes them from metal.

### Emergency life support

For when the plant is out, or a room is cut off from it. Take EMERGENCY LIFE SUPPORT from a shelf onto your back, aim at a power port and press 4. It keeps up the air in that room, and in others only through open doors. Shut the doors to make it last: a tank runs for 10 minutes divided by the number of rooms it is filling. It rests while the air is full, and where a plant still does the job. Its lamp turns red without power or oxygen. Click it with an OXYGEN TANK in hand to swap the tank, or with empty hands to take it down.

### Fire suppression

A FIRE SUPPRESSION UNIT goes on a power port in the same way, off a shelf or from the supply shop. It sprays foam on every fire that it gets at until that is out. Where the port is matters: the spray fills a dome over the wall that it is on, 10 m in every direction and as strong far away as close by, but does not get behind machines or walls. It does go through an open door. Aim at a port with the unit on your back to see how much of the room it would cover there. A crowded room may need two. It holds enough for a minute of spraying on one fire. Click it with a FOAM CANISTER in hand to refill it, or with empty hands to take it down. Its lamp turns red without power or foam, and it can be shot to pieces.

### Tools

You start with nothing on you. Every tool is an object that lies in a storage slot somewhere, and looks there as it does in your hand: LASER CUTTER, MOUNT SAW, ROCK DRILL, FOAM SPRAYER, REPAIR TOOL, FIRE EXTINGUISHER, PISTOL and SHOTGUN. The lockers of the command deck, behind the bridge, have two sprayers and two repair tools along with foam and hull plates. A TOOL RACK in the hangar has two lasers, a saw and a drill. Fire extinguishers hang in brackets on the wall of the command deck and of every engine room. More of them are under UTILITY in the yard, for the side walls of rooms. Every ship leaves port with at least one of each tool. A shotgun is too long for a small slot and looks smaller there. The bars at the sides of a SHELF and a MEDIUM SHELF, and at the ends of the lockers, have hooks for one each, at full length.

- Your back holds one more thing: a hull plate, a breaching charge, a door seal or emergency life support. Click one to put it on. Press 4 to use it, whatever is in your hands.
- Your belt holds two tools. With empty hands, click a tool to put it on your belt. If the belt is full, or you have one of that kind, it takes the place of one of yours, which goes where the new one was.
- Press 2 or 3 to take one of the two in hand, and 1 or right click to empty your hands. You use one at a time.
- You have two pockets for small supplies: a medkit, a rounds box or emergency oxygen. Hold one and press 5 or 6 to pocket it, and again to take it out. V reloads a gun from a rounds box in a pocket.
- R changes what you have in hand for the item you look at. Yours goes where that was if it fits there, and otherwise you let go of it and it floats. If you look at a free slot or a stack instead, R puts it there. With empty hands it is what is on your back that goes there. Any free slot will do, so a tool can take the place of a box.
- Hold R to drop what you have in hand, or with empty hands what is on your back, wherever you look.
- Hold 1 to 6 while you look at an item to change what is in that place for it: your hands, one of the two on your belt, your back or a pocket. What was there goes into the slot or is dropped, as with R.
- A sprayer, repair tool, extinguisher or gun keeps what is left in it, so the one you put away half empty is still half empty.
- You need empty hands to carry boxes, move scrap or load a gun. Taking a tool in hand pockets what you hold if it is small and there is room, and lets go of it otherwise.

The bottom left of the visor shows your hands, both places on the belt, your back and your pockets. There is no other list of what you carry. A helmet bends the edges of what you see a little. Tools stay where you leave them. A ship from the yard comes with a new set.

### People and tasks

There are people at the station and aboard some ships who do not want to shoot you. Their names float over their heads. Look at one from up close with empty hands and press F to talk. Pick an answer with 1 to 4, and press F to walk away.

Others call by radio. A line on the visor tells you who, and you answer at the [sensor station](#the-sensor-station). Not everybody tells the truth. Some calls come in after a trip, and sometimes a ship stops you on your way. What you say decides what happens next, and so does what you do: whoever you attack fights back.

What comes of it is a place with a red ring on your map, named after what it is, such as CAPTAIN ODA'S DISTRESS CALL. Go there when you like, or never. It stays where it is for as long as you are in that system, also if you leave early and come back. Only what you have begun and have to finish somewhere else, such as a delivery or passengers to bring to a station, stays on the visor. If any station will do, all of them are marked. If somebody stops you on the way to a stop, the exit leads on to it afterwards.

- **Raiders** may ask for your cargo before they shoot. If you let them, two of them come aboard, take what they can carry and go. You can change your mind at any time.
- **Maydays** come from ships in trouble. If they are honest, the people come over in their suits and ride along until you dock. Any station pays the reward.
- **A red beacon** aboard some raiders shows where they come from. Pick it up if you want to go there. Their home is dug into an asteroid, and nothing you can shoot gets through the rock. A drill does. Fly up to the tunnel, board it and clear it by hand.

### Looks

Every ship and station has a style: HAULER for yours and its friends, STATION, or RAIDER. A style is its colors, how worn it is, the size of its plates and the kind of details on its outside. Large blocks can be built around a station as well: GATE, HARBOUR, OUTPOST or DEPOT, with towers, pipes, tanks and trusses, all far larger than anything on a ship.

To design ships and stations for encounters, run `cargo run --release --locked -- --workshop` and open one from there. **P** changes its style and **O** what is built around it, the list then has the parts of stations too, and the wheel zooms out far enough for all of it. Both are saved in the ship file, as lines such as `!STYLE raider` and `!WORKS outpost`.

New styles go in [styles.toml](styles.toml), where the comments at the top explain everything. What is built around a station is code, in `src/works.rs`: copy one of its functions and add its name to `KINDS`.

There is no gravity anywhere, so nothing in the game should need any: no cranes, legs, stairs, railings or trees, and flames and smoke spread evenly.

### Effects

[effects.toml](effects.toml) says what there is to see when something fires, hits or blows up, in layers: sparks, clouds, shock waves, glare and light. A new weapon needs nothing there. It gets the general effects, and a table such as `[muzzle.MY_GUN]` or `[hit.MY_GUN]` with the id of its module gives it its own. `like` and `scale` take over another one, larger or smaller. To see one without playing, render it at any moment, here 0.2 seconds in:

`cargo run --release --locked -- --render blast.png 1280 1 effect-blast.TORPEDO-0.2 --ship ships/armed_raider.txt --clean`

`effect-all-0.5` shows a bit of everything, and `range:CHAIN_TURRET:gun:1` a weapon on the gun range after a second of firing.

### Sounds

[sounds.toml](sounds.toml) lists every sound in the game, with what it should be like and what sets it off. To add recordings, run

`cargo run --release --locked -- --sounds`

It opens a page in your browser with the whole list. Drop a file on a sound and it is in the game, which picks it up in about a second if it runs from the same project. WAV, AIFF, FLAC, MP3, AAC and OGG Vorbis work. Several files for one sound are takes, and the game picks one at random each time. Silence, loudness and the seams of loops are taken care of. The files go to [sounds/](sounds/README.md), and builds of the game carry them inside. Until a sound has a recording, the game makes a simple placeholder for it from [placeholders.toml](placeholders.toml), which the page can also turn off.

Sounds depend on what happens and not on what did it. A hole sounds as large as it is, whatever made it. Every condition of the ship and of the suit has an alarm of its own, and alarms take turns, so you can learn to tell what is wrong with your eyes shut. Nothing is heard through a vacuum. Sound comes through the air of a room and of others through open doors, dully through the metal that you touch, or as the gas of a blast or a leak that reaches your helmet. The alarms of the ship come out of the loudspeakers next to its emergency lights. Shoot those in a room and it goes quiet there. Where they cannot be heard, the radio of a suit brings the alarms.

In a shared game you can talk. Hold Y, or press M for an open microphone or none. In the same room your friend hears you from where you are, duller through a helmet. Anywhere else you come over the radio if they wear a suit, and out of the loudspeakers of the ship if not. A synth has a radio built in. Whoever dies in the middle of a word leaves a second or two of static. The system asks once whether the game may use the microphone. Nothing is recorded, and it goes straight to your friend's computer like everything else in the game.

Set `NOMINAL_SOUND_LOG=1` to print each sound as it plays.

### Gun range

GUN RANGE in the main menu, or `cargo run --release --locked -- --range`, opens a place to try out weapons and tools and to change how strong they are. In front of you is a ship that stays where it is, with a dummy in every room, every other one in a suit. Name a weapon and a ship to begin with those: `--range shotgun --target gunship`.

| Key | |
| --- | --- |
| F3 | Go aboard the target, next to the last hole, and back to the weapon |
| F4 | Next weapon or tool. New ones in modules/ are there by themselves |
| F5 | A whole target again. Your changes stay |
| F6, F7, K | Another ship, another distance, turn the target |
| F8 | Turn the target's point defense off, or back on. Turn it off to see what a torpedo does when it hits |
| Up, down | Pick a number |
| Left, right | Change it. With Shift in larger steps |
| Backspace | That number as the game was built |
| F12 | Save |

With Shift, F4, F6 and F7 go back. The list on the left shows what the target has lost, which modules are hit, how every dummy is, and for the dead what killed them, after how many shots and how long. You cannot be hurt and do not run out of ammunition. Set charges with 4.

From the main menu, F2 twice goes back there and your changes are gone. To save them, start the range from the command line, in the project.

Changes work at once. Saving writes them to [balance.toml](balance.toml), and the stats of a ship weapon to its file in modules/, so everyone gets them with the next build. Two people need the same build to play together. You can also edit balance.toml by hand.

To make encounters of your own, see [scenarios/README.md](scenarios/README.md). `--workshop` opens an editor for them in your browser.

### Bounties

A bounty from the board, marked with a red ring on the map, is a hostile ship with a crew aboard, a RAIDER or a GUNSHIP. From the third system on it can be a HEAVY RAIDER, which is much harder. Unknown signals can turn out to be hostile too. The MILITARY SHIP is made for this. The SALVAGER only has a railgun, so think twice or buy more guns first. The other ship starts 300 m off and holds its fire for a few seconds. Then it closes in, circles you and shoots. Arrive cold and it does not know that you are there.

Raiders on the way, and the officers of a patrol, may call and demand that you surrender and take the power off your guns. They can tell whether you have. Switch every gun off on the breaker panel, point defense may stay on. Raiders then come for your cargo, and a patrol looks you over and pays for your time. Say yes and leave a gun on, or switch one back on too soon, and they open fire.

You win once everyone over there is dead or out of the fight, whichever way you do it, or once you accept their surrender. The top right shows how many are left. After that the ship is yours to scrap.

A crew that cannot shoot any more, and has hardly any air or no power left, calls to surrender. Answer at the sensor station. If you accept, they put down their weapons and you get the bounty. If you refuse, up to four of them come over in their suits to board you, and those who are left may ask again later. They hold their fire while they wait, but they also go on with repairs, and take the offer back if they get their guns working. No answer for two minutes counts as a yes.

Both raiders keep cubes of gold: the HEAVY RAIDER in a storeroom marked MEDIUM STORAGE, and the RAIDER on its shelves. Carry them over to your ship and sell them like any metal. Whatever is blown up takes its gold with it, so it pays to board.

- **Shoot them out.** Slugs and torpedoes hurt people as well as hulls. A hit that goes right through the hull throws splinters into the room behind it, while one that the hull stops throws none. A blast still stuns and hurts through a wall. Open the rooms to space and whoever has no suit is in trouble.
- **Blow the ship up.** A module or a piece of equipment that loses too much to shots and blasts is destroyed. It bursts into its walls and whatever stood in it, and no repair tool brings it back. Laser and beam cutters never do that.
- **Board.** Put on a suit, take a gun from the lockers and cross over. A BREACHING CHARGE makes a door where there is none: with one on your back, press 4 at a hull, and get well away within 5 seconds. Their doors are [locked](#locked-doors).

None of them has railguns or torpedoes. The RAIDER has a chain gun and a frag cannon, and one gunner who uses them in turn. The GUNSHIP is larger, with two chain guns, a frag cannon and an autocannon, two of them manned at once. The HEAVY RAIDER has two of each, four manned at once, a crew of eleven and sixteen point defense turrets that cover every side. Torpedoes do not get through to her at first, even two at once. One hit puts a turret out, so clear a side with the railgun or the chain gun, keep that side toward you and then send torpedoes in. Stay inside while they shoot, frag cannons kill anybody on the hull. Turrets on one ship track together: the more of them work, the faster each one locks on. That goes for your own ship too.

The enemy crew are people like you. A pilot and gunners sit at their consoles, engineers put out fires, patch holes, mend what is broken and load guns, and marines come after boarders. The pilot turns the side with the most guns toward you. If a pilot or gunner dies somebody else takes the seat. Like you, they cannot work a console in a suit. When a room loses its air, whoever is in there puts one on, leaves the console and helps with repairs, and somebody goes back once the hole is closed and there is air again. So a hole in the room with the WEAPONS STATION silences the guns for as long as it stays open. If they cannot get them back, some of them try to board you as a last resort. The last two leave their seats to hunt down whoever boards.

If your own ship loses every bridge, engine or trunk hub for good, the run is over.

### The crafter

The hangar of the SALVAGE TUG has a CRAFTER, in the corner beside the doors. In the yard, a BAY CRAFTER goes in any hangar, and the one under INSIDE on the wall of any room. They share the metal and water that you put in, and the one you clicked last does the work. Click it with a cube of metal or ice in hand to put that in. Ice melts into water. With empty hands, click it to choose what it makes. The next piece comes out on the tray in front.

| Makes | Out of | Time | Power |
| --- | --- | --- | --- |
| HULL PLATES | 200 kg of metal | 6 s | 4 MW |
| SLUG CASE of 6 railgun rounds | 600 kg of metal | 20 s | 14 MW |
| SHELL CASE | 500 kg of metal | 15 s | 8 MW |
| TORPEDO CASE | 400 kg of metal | 20 s | 8 MW |
| HEAVY SHELL | 400 kg of metal | 20 s | 8 MW |
| FOAM CANISTER | 60 kg of water | 5 s | 3 MW |
| OXYGEN PACK | 10 kg of water | 5 s | 3 MW |

- It goes on with the same thing until it runs out. It holds up to 4 t of each. If it is set to something it has nothing for, a cube of the other kind switches it over.
- The tray holds 3 pieces, or 2 on the one for rooms. When it is full the crafter waits.
- It draws nothing while it waits. Rolling slugs dims the cabin lights and makes heat, and if the reactors and batteries cannot keep up, the breaker trips.
- With a [REPAIR BOTS](#repair-bots) station aboard and CRAFTING ORDERS allowed on the depot, a crafter in a room also makes what is short on your shelves. That comes first, after the piece it is at.
- A small screen on an arm shows what it makes, how long that takes, and the metal and water in it. The compactor has one too, with its load and what is in the pens.
- It has a row of its own on the breaker panel, so you can stop it there. It carries on where it left off.

### Asteroids

An asteroid is made of one thing: rock, metal or ice. Those of ice are comets, and the sun blows a tail off them that shows from far away. Small ones, up to 3 m across, also drift about near wrecks, in fights and around larger asteroids, up to four of them in one place. They are loose pieces like any other, so grab them by hand or with the arm. The radar says what each of them is.

Larger ones are on the map, as an ASTEROID or a COMET. No contract is needed. The job goes like a wreck. Fly out, break it up, bring the chunks in, compact them and sell the cubes, put them in the [crafter](#the-crafter), or make [fuel](#the-ice-refinery) out of the ice. Rock pays nothing, and the compactor throws it away.

The ROCK DRILL is made for this. Hold it on an asteroid from up to 2.5 m away. Cracks spread through rock for about two seconds, and then all of it within a metre or so breaks into chunks of about 70 cm. Metal does the same, more slowly. In scrap the drill only makes small holes. It also works on a [drone](#drones).

Ice is brittle. A drill, a shot, an explosion or a hard knock starts cracks in it that go on by themselves, along the borders of the plates and grains it is made of and along older cracks. Where they meet, whole slabs come off and drift apart. Hit a comet hard enough and it falls to pieces.

| | A tonne pays | A cube holds | What it is for |
| --- | --- | --- | --- |
| Metal | 600 CR | 1 t | Plates and ammunition from the crafter |
| Ice, pale blue | 250 CR | 1 t | Fuel from the refinery, foam and oxygen from the crafter |
| Gold, which raiders have and a few rocks hide | 12 000 CR | 250 kg | Nothing |

- The gunner and anyone on foot see what an asteroid is made of and what that pays when they point at it.
- Asteroids are solid where ships are hollow, so chunks are heavier than they look. The largest piece that fits in the compactor can weigh 20 tonnes, and it holds 40. The magnets of a hangar hold any part of an asteroid that fits inside, or a small one whole. Once it is cut apart you can take every part by hand or with a drone, the largest too.
- Pointing at a loose piece tells how much metal or ice is in it. Whatever is left in the compactor comes out as a lighter cube a few seconds after the last piece went in.
- The top right shows how much of the asteroid is secured so far.

### The ice refinery

An ICE REFINERY turns ice into fuel for the ship it is on. The SALVAGE TUG has one in its hangar, and the yard sells it under UTILITY for a large hardpoint, inside or out. Click it with a cube of ice in hand, or push a loose piece of up to 2.2 m into it and click. It melts 6 tonnes a minute and keeps 70 % as fuel, which runs straight into the tanks. It holds 6 tonnes of ice and waits when the tanks are full. A screen shows the ice, the fuel and how fast it goes.

Fuel at a station costs 200 CR a tonne, so a comet on the way is worth a stop.

### The mining guild

The miners' guild has an office at the station where a run begins, and only there. HOLLIS in it tells you what the guild is. Talk with F.

Its jobs hang on the contracts board of every station, up to two at a time between the deliveries and bounties, and look like any other contract. The board has a column for the faction that each one is for. It is blank for deliveries and bounties, which are for nobody in particular. They want more than a full hold.

| Job | What it takes | Pays |
| --- | --- | --- |
| COLD START | Feed a comet to the stills of a barge without fuel | 5000 CR |
| CORE SAMPLE | Dig a lump of gold out of a rock without breaking it | 6000 CR |
| ONE PIECE | Bring home a slab of 12 t of metal | 5000 CR |
| TRAPPED SHIFT, after CORE SAMPLE | Dig three people out of a mine before their air runs out | 9000 CR |
| CLAIM JUMPERS, after ONE PIECE | Mine beside a rig and keep raiders off it | 15 000 CR |
| PARTY ICE | A block of 3 t of ice in one piece | 6000 CR |
| SQUATTERS | Dig into a mine and clear it of four pirates | 14 000 CR |

The last two come up again after you did them. The others can be taken again until they went well.

Leaving the place without what the job takes fails it, and the countdown warns you. The guild then tells you what was missing. What you have on board is still yours to sell.

Some of the jobs also clear you for equipment that nobody sells to strangers. They only say so once they are done. It stays cleared for the whole run, in every shipyard and SUPPLY SHOP, and is listed as LOCKED until then.

| Equipment | What it does |
| --- | --- |
| COMET STILL | A refinery three times as fast that keeps 95 % |
| BLASTING CHARGE | Stick it on an asteroid, get away, and it cracks open |
| ORE COLLECTOR | Pulls loose metal and ice into the compactor and the refinery by itself |
| BIT FORGE | Every drill of the crew works more than twice as fast |
| BREAKER TURRET | Cracks asteroids from up to 120 m away |

### Deliveries

Deliveries come from the board, and have a red ring on the map. Go there. It is a FREIGHT DEPOT, where the containers wait on magnetic racks. Each is 2.2 m wide and weighs several tonnes, so bring a ship with an open bay and either a ROBOT ARM or a drone. The SALVAGER does it with its arm and the EXPLORER with its drone.

1. Take each container with the arm, or with the manipulator of a drone, set it down in your bay and let go. The floor holds it.
2. With at least one aboard, the OUTPOST is marked on the map. Go there whenever you like, the containers stay in your bay until then. Any outpost takes them, also in another system. Whatever you leave behind is lost.
3. Put each container on a free rack there and let go. It pays as soon as the rack has it, and less if it is damaged.
4. Then pick your next place. Containers you still have come along to the next outpost.

### Wounds

Everything that flies through a ship can hit you, on whatever part of your body is in the way. A figure at the top left of the visor shows how each part is doing: it fills up with what is left, a cross means that the part is of no use, a stump that it is gone, and it flashes when it is hit. Wounds show on everybody's body too. The figure is there while anything is wrong with you and outside, and fades away a few seconds after all is well.

| | |
| --- | --- |
| Head, torso | At nothing left, you die |
| Arms | One of no use: slower to reload, a shaky aim. Both: no tools |
| Legs | Slower on your feet in spin gravity |
| Lost arms and legs | At nothing left, a hit blows an arm or a leg off. It bleeds heavily and kills in about a minute, and only a MEDKIT stops that. The station gives you a new one |
| Bleeding | Drains the torso until it stops or a MEDKIT stops it |
| Open space | Kills in about 20 seconds without a suit, however much oxygen you have |
| No power | Only for a synth or a telly: 30 seconds after its battery is empty, away from your ship |
| No oxygen | A suit has four minutes. EMERGENCY OXYGEN gives two more in thin air, but it is no suit |
| Gunfire | A suit stops half of what a pistol or a shotgun does, and its helmet more. It is no help against ship guns, splinters or the beam |
| Heat | A burning or overheated room burns you, less so in a suit |
| Blasts | Stun you, and knock you out if they are close |
| Dead bodies | Keep shooting and they come apart until nothing is left. Whoever dies at a console leaves it to the next one |
| G force | More than 4 g for long darkens your view, then knocks you out, then kills. Ease off in time |

Click with a MEDKIT in hand to patch yourself up, or look at your friend to patch them up. The station's deck heals you for free, and every station has a MEDBAY off the hall.

A MEDBAY is a surgeon built into the wall of a room. Stand in front of it: it stops all bleeding at once, then heals one part of the body at a time, the head and the torso first. The figure on your visor shows which. It needs power, and it cannot bring back a lost arm or leg. Once the rest of you is healed it fits a simple spare one for free, which is weaker and slower than your own. Bad wounds leave a scar on the head, hands and feet.

The SUPPLY SHOP sells better ones. Take one to any MEDBAY and click there with it in hand. It goes where a limb is missing or a spare one is, or else replaces a good one:

| Limb | How it compares to your own |
|---|---|
| GROWN ARM, GROWN LEG | The same as your own |
| ROBOT ARM, ROBOT LEG | Tougher, a stronger arm and a faster leg, and it does not bleed |
| CLAW ARM | Toughest, and two and a half times as strong, but your aim shakes a little |
| TALON LEG | Toughest, and pushes off the hardest |

### Fire

A hit on wiring or machinery can start a fire. It uses up the room's oxygen, heats everything in it, burns through wiring and consoles, and spreads. Without weight no way is up, so it sits on walls and ceilings as well as on the floor. While the ship accelerates the flames lean back, and fire jumps somewhat sooner, and more to that side. Its color shows how much air it has: yellow with plenty, then red and see-through, and a faint blue ball just before it dies. Soot stays behind until the ship docks at a station or that part of the hull is welded. Hold an EXTINGUISHER on it: the spray goes out in a wide cone and gets around bunks and other furniture, but not through the walls between rooms. It pushes you back quite a bit. Or take its air away: shut the valve, or open the room to space.

### Loose objects

Ammunition, foam, hull plates, tools, scrap cubes and crates of parts are real objects. All of them reload, refill or repair something, or sell. With hands selected, click one to take it. Aim at a free slot of its size or larger and click to secure it there, or click elsewhere to let go. Pens, cargo cages, scrap racks and cargo stacks have no slots. There you stack things on top of each other, whatever they are, and mix them as you like. Loose objects drift when the ship accelerates.

The DEPOT is a screen on the wall of a room that lists all of it: goods, ammunition, tools and metals, how many are aboard, and what they are worth. Behind each thing is the least there should be, with buttons for less and more. What is short of that is red. There may always be more, and nobody takes away what is over. Touch a name to hear which rooms have it. Touch CRAFTING ORDERS at the top to let the repair bots have a crafter make what is short, if the ship has both. Without that the depot only orders from the shop. While you are docked at a station with a shop, touch BUY beside a thing to order what is missing of it, or the bottom line for everything, as far as your credits go. Whatever the ship set out with counts as missing once it is used up. What you bought waits in crates in the station's cargo bay. If you have repair bots, they fly over through the airbridge and put it on the shelves, as long as STOCK SHELVES is on. Until it is aboard the depot shows it as DUE and does not order it again. Crates aboard count as well, packed or not. So does what the crew has in their hands, on their backs or in their pockets, and what lies about. As long as you have something from a locked slot on you, that slot stays free for it and the depot says CARRIED. The bots only bring another once it is used up. A ship may have two of them, and they show the same.

Look at a free slot, a stack or a power port, and a line shows where and how what you hold would sit there. With empty hands it does so for what is on your back.

Every slot has a LABEL on its front with the name of what is in it and a padlock. A shut padlock means that the slot is kept for that thing, and that it is on the order of the depot. T locks a slot for what you hold, or with empty hands for what is in it, and T again locks the rest of that shelf. With empty hands T unlocks a slot. Supplies that a ship starts with are locked in their slots already, and so are the cases on a shelf for ammunition. Weapons, other ammunition and breaching charges are not. The depot asks for at least as many of a thing as there are slots locked for it, and behind each thing it shows STOCKED, how many are SHORT, or how many of its locked slots are filled.

With STOCK SHELVES on, repair bots that have nothing to mend fill locked slots with goods and ammunition from storage rooms, the pens of a hangar and supply crates. The rooms you use come first, then the storage rooms. They also put away what has floated about for a minute. They leave unlocked shelves as they are, and never touch tools, metals or scrap.

Inside rooms, a SHELF has 9 small slots, a SMALL SHELF 3, a MEDIUM SHELF 2 medium ones, and a CARGO STACK takes 12 items on top of each other. Racks, cages and outside lockers go on the hull or in a hangar. The loading bay has a wide outer door and cargo ports are wider than the rest.

Whoever fires sees and hears what became of it, also after they have left the gun. A white cross and a crunch mean that a shot did harm. A blue diamond and a ping mean that it landed on armor or bounced off. A red cross, INTERCEPTED and a low buzz mean that a torpedo or heavy shell was shot down. The marks are where it happened, or in the middle of the screen if that is out of view.

Point defense is on from the start. It fires by itself at torpedoes from other ships within 120 m, inside a cone that reaches 75 degrees to each side of straight out from its mount, and only if its own hull is not in the way. Every ship that the yard sells has at least three turrets. A turret has to follow each torpedo for half a second to lock on, and swing around and steady, before it opens fire. Only a torpedo launched from very close gets there first. A second torpedo needs a lock of its own. From farther out it stops nearly all of them, though several at once can swamp it, and one from outside the cone meets no fire at all. Cover each side you care about with its own turret. It sees heavy shells coming from 230 m and locks onto them faster, since they fly straight. From far away one turret stops nearly all of them, and from within about 60 m they get through. It cannot stop slugs. The turret is delicate: one hit from anything, even a single chain gun shell, puts it out, and a few tear it off. The repair tool can rebuild it.

Guns go on the outside of the hull, on any free face, and the HEAVY ARTILLERY takes up a whole one. Each one brings its own camera. A WEAPONS STATION in any room on the same copper trunk works all of them, up to six. Its large screen shows the gun you are aiming, and the small ones show the rest. Press 1 to 6 to change guns. A ship can have up to four stations, so several people can work different guns at once. A gun on the roof or belly turns all the way around and starts out facing the way T turned it in the yard. One on a side covers everything on that side. A torpedo's camera takes over the large screen while you steer it, and changing guns lets go of it.

| Weapon | Takes | What it does |
| --- | --- | --- |
| RAILGUN | SLUGS, 6 | One narrow hole through several walls |
| BURST RAILGUN | SLUGS, 12 | Three lighter slugs with each click, close together. More damage on the target and more ammunition gone, and none of them gets as deep |
| CHAIN GUN | SHELLS or AMMO, 240 | Hold to fire. Shreds equipment, but a hull takes a while |
| AUTOCANNON | SHELLS, 40 | Hold to fire explosive rounds, 100 a minute. A hit on equipment tears a big piece out. A hit on a hull strips the surface around it and makes one small hole through the wall |
| HEAVY ARTILLERY | HEAVY SHELL, 2 | Two fast shells, then somebody has to load it. They burst into fragments like a torpedo, only heavier, and cannot be steered. Lead your target. They are live after about 20 m |
| TORPEDO LAUNCHER | TORPEDO, 4 | You steer it by its camera |
| BEAM CUTTER | nothing | Cuts anything within 30 m |
| PULSE LASER | nothing | Hold for two pulses a second, out to 400 m. Each burns off a patch of the surface and never makes a hole, so go for the equipment on the hull. Huge draw, very hot |
| FRAG CANNON | SHELLS, 10 | A cloud of small fragments. Each one only takes a single cell off a hull, so it wears down thin equipment and does not get through walls. Anybody outside in front of it is dead |

Guns are loaded by hand, or by [repair bots](#repair-bots). Look for the orange hatch on the inside of the wall the gun stands on. Carry a case there, aim at the hatch and click. Torpedoes and heavy shells go in one at a time. Looking at the hatch with empty hands shows how many rounds are left. Where shelves or screens cover the wall there is no hatch, and a click anywhere in the room loads the gun. The beam cutter and the pulse laser need no ammunition, so they can also stand on a truss.

Point defense is loaded the same way, with SHELLS or AMMO boxes, and one of either fills it up. It holds 120 rounds, and every console shows how many are left. It fires by itself, so look after it before a fight, or leave that to the repair bots. There is no special room for ammunition. A DEEP SHELF holds four large cases, so put one close to the guns, and choose [what is on it](#what-is-on-the-shelves) in the yard. Everything that takes ammunition needs a room behind it. On older ships of your own a turret without one still loads itself from shelves on the same copper trunk.

**Fuel and ammunition blow up.** A shot from a ship's gun that hits a fuel tank with fuel in it inside the hull, or a case of ammunition, sets it off. The blast wrecks things nearby, starts a large fire, and is deadly for anyone in the room. It also sets off tanks and cases close to it, one after another. So keep them apart from each other, and away from where people sit. Pistols and shotguns do not set anything off, and neither does a hit on an empty tank. The numbers are under `[cookoff]` in `balance.toml`.

The helm and the weapons station have no windows. Their screens work as long as the room has power and most of the glass is whole. Every screen can take some holes: its picture tears, snows and loses its colors around the break, and it goes dark once 40 % of the glass is gone. A reactor runs without its screen, and its switches still work, so only the core, the wiring or the end of the whole reactor stop it. The repair tool and the repair bots bring screens back. A gun stops working, and its screen goes dark, once about a third of it is shot away. The repair tool can rebuild one. Ships saved with the older gun rooms still load, and those reload from the shelves as well. Cupolas, galleries and hatches still have glass.

Hatches start shut and have windows. A hole then empties one room rather than the ship.

## Controls

| Input | Action |
| --- | --- |
| Mouse, arrows | Look, point the ship or aim gun |
| WASD, Space / C | Forward, left, back, right, up / down |
| Q / E | Roll |
| X | Brake, hold on, or climb with WASD in spin gravity. While floating, hold X at a wall and press Space to push off the way you look. At the helm, match speed with the lock |
| Shift, Z | Faster suit movement, toggle suit stabilization. At the helm, Z toggles drift damping |
| T, H | At a console: lock on or let go, keep the nose on the lock |
| R | At the helm: free spin. On foot: change what is in your hands for the item ahead, or put it into the slot there. Hold it to drop it |
| Hold 1 to 6 | Change what is in your hands, on your belt, on your back or in that pocket for the item ahead |
| N | At the helm, blue hoops along the way the ship drifts, with how far off they are and when it gets there. Each is as large as the ship looks along the chosen camera |
| Alt | At the helm, a short press takes your hands off the stick, and another puts them back. In between the mouse looks around, and a click locks onto a ship on the large screen, picks a camera or throws a switch. Hold it for a quick look. At the sensor station it does the same for the cursor, and a click presses keys |
| 1 / 2 / 3 | Empty hands / first tool on the belt / second tool |
| 4 | Use what is on your back: set the charge, fit life support to a port, or get out the repair tool for a hull plate |
| 5 / 6 | Put the small thing in your hands into a pocket, or take it out |
| Left click | Touch, shoot, launch or detonate. Hold to cut with the laser, saw, drill, spray foam, weld, fire the chain gun or cut with the beam |
| Wheel | Zoom in, up to 10x. With the laser cutter in hand, width of the cut from 10 to 40 cm. The laser reaches 3 m, goes 2.5 m deep and only cuts scrap |
| Middle click | Jump to 4x zoom and back |
| 1 to 6, or click, at the helm | Choose the camera on the large screen |
| Shift at the helm or a gun | Hold for 4x zoom |
| 1 to 6 at a weapons station | Pick a gun |
| Right click | Refill the foam sprayer from a canister in view, put tool away, leave a station or let go of a torpedo |
| F | Use equipped action or release station |
| G / L | Toggle nearby inline hatch / suit lamp |
| V | Reload the gun in hand. With none in hand, toggle leak vision, on by default |
| H | On foot: shoot the grapple, or let go of its line. In space: follow the lock |
| Tab | Toggle visor |
| O | See yourself from behind, or go back to your own eyes. It works on foot, in space and in a seat, and the crosshair stays on what you aim at |
| U | In third person: let the camera fly by itself through ship and walls, or bring it back. WASD, Space / C, Q / E and the mouse move it, Shift is faster and the wheel sets the speed. Your body stays where it is meanwhile, and the game goes on. It gets up to 120 m away |
| P | Save a picture of the game to the Nominal folder in your Pictures, without pausing. With Shift, leave out the visor |
| Esc, F1 or Enter | Pause or resume |
| B | On the station: open the shipyard |
| F2 twice | Go back to the main menu, or end the shift with a friend |
| J | At the helm: lock onto the exit, the way to the next place |
| F5 | Start over at the station |
| F8 | Debug: a small hole in whatever part of the ship is in front of you, up to 10 m away. Press it again to go deeper. Not on the station |
| F9 | Debug: refill the foam sprayer and get a new hull plate, except on a job |
| F10 | Quit |

On a Mac keyboard you may need Fn with the function keys. The optional first command-line argument selects internal render width, default 800 on Mac and 1120 elsewhere. That is only for the world: text, screens, switches and marks are always as sharp as the window. Without that number, the game measures how long the graphics card takes and draws the world as finely as it can at 60 pictures a second. Try `cargo run --release --locked -- 800` for a fixed size.

## Prototype scope

Suits carry two tools, one thing on the back and one object in hand. Wrecks have no crew, power or air. Loose pieces shove things about without hurting anybody. No save system. Loose pieces of ship bump into hulls and each other, and can be cut, carried and stowed. Small objects such as crates only bump into the ship. At most 400 pieces of debris can be about at once. Tiny chips are discarded.

## Development

On Linux, sound needs the headers of ALSA to build: `libasound2-dev` on Debian and Ubuntu, `alsa-lib-devel` on Fedora.

Add `--ship 0` to an offscreen render, or a path to a saved ship, to view a yard-built ship. Its views are start, bow, no-signal, yard, cutaway, inspect, inspect-room, deck, bunks, lockers, quarters, nav, zoom, zoom-helm, hall, hall-up, hall-gallery, unit- and the name of one off the hall, scenario- and the name of one (from EYE toward TO, such as EYE=10,5,-60, in metres), station, station-aft, portrait- and then works, ring, front or behind, board, desk, buyer, buyer-desk, map-board, map-end, berth, berth-aft, outside, enemy, crew, boarding, fire, ruin, exit, spool, burn, transit, brake, job, asteroid, asteroid-cut, asteroid-helm, asteroid-scan, asteroid-ice, asteroid-rock, comet, comet-near, comet-drill, comet-slug, comet-torpedo, strays, ore, refinery, crafter, crafter-foam, crafter-plates, in-reactor, in-life, in-guns, in-drones, in-arm, in-tank, in-lockers, mouth, mouth-in, mate, arm, arm-desk, bay, bay-work, cubes, button, tools, backs, backs-charge, bay-camera, grab, wreck-tug, lobby, lock, lock-nav, lock-edge, helm, power, engine, rail, hull, hot, carry, foam, weld, leak, leak-behind, life, pipes, pipes-cut, outlet, wire, wire-cut, alert, alert-off, breather, breather-worn, lights, lights-gun, lights-flicker, hurt, nav-keys, nav-tray, nav-system, nav-gate, nav-next, nav-near, nav-view, nav-kind and nav-sky (with --part for a distance, a system, or a system and a place in it), nav-course, nav-around, nav-course-sector, nav-sector, nav-star, nav-tactical, nav-ship, nav-hull, nav-cut, nav-life, nav-room, nav-own, nav-call and nav-talk (with --part for a scenario), nav-goals, task, task-leave, task-failed, nav-glass, nav-glass-sector, nav-glass-tactical, outlines, outlines-helm, cover, cover-inside, cover-firing, viewing, viewing-split, viewing-side, viewing-aft, viewing-seats, viewing-radar, viewing-pages, drone-bay, drone-open, drone-desk, drone-tools, drone-repair, drone-out, drone-fly, bots, bots-haul, bots-foam, bots-weld, bots-metal, stores, stores-ammo, stores-tools, stores-metals, labels, labels-offer, labels-pick, labels-router, display- and the number of a small screen, paused, haul-push, haul-pull, haul-hold, haul-box, haul-mate, haul-mate-pull, grapple, grapple-mate, carry-pockets, carry-swap, carry-drop, visor, visor-off, extinguisher, shelf- and the number of a shelf, lockers-port, lockers-starboard, mate-foam, crafter-room, hold- or mate-hold- and then laser, foam, saw, weld, pistol, shotgun or extinguisher, locked, reactor, reactor-side, push, locker, locker-room, airlock, split, mount- and the number of a gun, and a part number with an optional -aft.

Add `--behind` for the view from behind, or `--free` and a place such as `60,30,120` for the free camera. That is right, up and back from the eyes, in cells.

Add `--time` to see how long pictures take, with the time of each pass on the graphics card.

Add `--part ENGINE` to the yard view to choose the part being placed.

### Tests

Tests only protect against major bugs: a crash, a ship, module, scenario or shader that does not load, two computers in a shared game that no longer agree, or a crew that gets stuck and cannot go on. There are few of them, in `tests/core`, and it should stay that way. Do not add one for how a feature behaves, how strong something is, how it looks or what a message says. Try those out in the game or on the gun range. When a change makes a test fail that does not guard against a major bug, delete the test.

Run them with `cargo test --locked --release`. Add `-- --include-ignored` for the one that needs a graphics card.

### Pictures

Offscreen example: `cargo run --locked --release -- --render rail.png 1120 8 rail`. Views include spawn, helm, power, branch, rail, shot, split, cabin, stern, cut, hull and help. Append --window 2560 to stretch the picture to that width, as a window does, --clean to hide visor text while preserving physical screens, and --style classic for the plain look before the main one. See ARCHITECTURE.md for implementation details.
