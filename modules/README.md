# Adding modules

Every module is an entry in a `.toml` file in this folder. Add one, build, and it shows up in the shipyard with its stats, power circuit, breaker row and saved-ship support. Files are picked up automatically, so split them however you like. Rust changes are needed only for a new kind of behavior.

The smallest useful module copies another and changes a few stats:

```toml
[[module]]
id = "REACTOR_SALVAGED"
like = "REACTOR"
name = "SALVAGED REACTOR"
note = "CHEAP AND HOT"
stats = { power = 13, heat = 11 }
```

`like` takes everything from the other module. Anything you list replaces it, except `stats` and `spread`, which are merged key by key.

To try modules without rebuilding, put them in any folder and run with `NOMINAL_MODULES=/path/to/folder`. A module with an existing `id` replaces the built-in one. Mistakes are skipped and shown in orange at the bottom of the shipyard, with the file and module name.

To try a weapon, run `cargo run --release --locked -- --range NAME`. How hard each kind of weapon hits is in `balance.toml`, and is the same for all weapons of one `system`. The stats here are for each module.

After adding one, run `cargo test --release`. It checks that every file can be read and that the example ships still hold together. Then build the new one in the yard and look at it from all sides.

## Fields

| Field | Meaning |
| --- | --- |
| `id` | Used in saved ships. Do not change it later. No spaces |
| `name` | Up to 16 characters |
| `group` | Heading in the parts list. New names make new headings. Parts in `STATION` are only for stations: no ship with one can fly |
| `note` | One line shown in the shipyard |
| `system` | What it does. See below. Leave out for plain rooms |
| `stats` | See below |
| `spread` | How far each stat may vary, such as `{ power = 0.3 }` for 30 % either way |
| `store` | Places for loose items |
| `price` | What the yard pays for it in working order, and what it asks for a new one. Leave out for parts that are only scrap |
| `cost` | What the yard asks for a part without a `price`. Everything it offers needs one or the other |
| `core` | Box around the part that has to survive, `[x, y, z, x, y, z]`, for hull modules. Equipment counts as a whole |
| `hold` | Box where magnets catch loose pieces, `[x, y, z, x, y, z]` |
| `draw` | Voxel shapes |

Hull modules also have:

| Field | Meaning |
| --- | --- |
| `shape` | `room`, `tube`, `shaft`, `truss`, `hangar`, which is open in front and never holds air, or `works`, a large open structure that its fixtures draw |
| `size` | Tiles as `[wide, 1, long]`, or more than one high for a hangar or works. A room of at least 3 by 3 can be 2 high, and gets a gallery all around. A tile is 3.2 m |
| `reserve` | Extra tiles without a hull, such as a nozzle |
| `ports` | Where other parts dock, such as `"aft"` or `"port@0,0,1"` for another tile. `"cargo:aft"` makes a cargo port |
| `clear` | Tiles that must stay empty, such as the space in front of a gun |
| `hardpoints` | Which faces take equipment, such as `["large up", "medium port"]`. Leave out to get every outer face. Each takes all sizes. The word in front only decides how its places are numbered in saved ships: `medium` on a room counts the pair first, anything else the middle |
| `inside` | Places on the inner walls, such as `"large port@0,1,0 0 -21"`: size, wall, then how far off the middle of the tile. That is along z and up on the sides, x and up at the back, and x and z on the ceiling. In a hangar they take storage, cameras and lights, and in other rooms only power ports. Add new ones at the end, since saved ships count them |
| `built` | Equipment that comes with a module and cannot be taken out, such as `"CRAFTER aft@2,0,2 -4 0"` or the power port of the command deck: id, wall, then how far off the middle of the tile |
| `fixed` | `true` if it may not be turned or tipped |
| `open` | `true` if crew cannot pass through |
| `retired` | `true` to hide it from the parts list while old ships can still use it |
| `lot` | The empty unit of a station that this can move into, such as `"LOT_MEDIUM"`. See below |
| `locked` | Who has to clear the crew before they can have one, such as `"MINING GUILD"`. Shown as LOCKED until a scenario does that with `{ unlock = "ID" }`. Items can have it too |
| `odds` | How likely it is to be the one that does, next to the others with that `lot` and the unit itself |
| `fixtures` | Built-in interiors: `command deck`, `helm`, `railgun`, `tubes`, `reactor`, `large reactor`, `drive`, `bank`, `windows`, `cupola`, `airlock`, `cargo door`, `scrubber`, `lockers`, `arm station`, `weapons station`, `drone station`, `drone cradle`, `viewing room`, `bay lock`, `compactor`, `oxygen station`, and for the station `concourse`, `vacant`, `fitting out`, `bonded store`, `guild office`, `contract board`, `shipyard desk`, `buyer`, `yard bay`, `fuel sphere`, `solar array`, `comms dish` |
| `pack` | Position of the wall battery as `[x, z]` |

### Shops on stations

Stations have empty units for rent off the concourse: `LOT_SMALL` (1 by 1 tile), `LOT_MEDIUM` (1 by 2), `LOT_LARGE` (2 by 2) and `LOT_HALL` (3 by 3 and two decks high, over the hall). `ships/station.txt` and `ships/waystation.txt` say where. When a station is made, each unit may go to a module that has it as its `lot`. The seed of the place decides, so a station always has the same shops, and no shop is there twice. A new one needs nothing but its module:

```toml
[[module]]
id = "GUN_SHOP"
like = "LOT_MEDIUM"
name = "GUN SHOP"
note = "WEAPONS NOBODY ELSE HAS"
lot = "LOT_MEDIUM"
odds = 0.05
fixtures = ["shop counter"]
```

The odds are weighed against `odds = 1` of a unit staying empty, and against the other modules for that unit, once for every unit. A gate station has nine medium ones, so 0.05 puts a shop on about one station in three, and 0.5 on nearly all of them. It keeps the size and the ports of the unit, or it is never chosen. For a shop that is always there, put its module in the ship file in place of the unit. What a counter does when somebody uses it is still up to the program: `shop counter` shows the price list of `shop.rs`. Give it a fixture of its own in `yard.rs` for something else. To look at one, render `unit-` and its name, such as `--render shop.png 1120 4 "unit-GUN SHOP" --ship 0`.

Equipment that goes inside rooms, in `interior.toml`, also has:

| Field | Meaning |
| --- | --- |
| `interior` | `true` to stand anywhere inside a plain room and nowhere else. Give it `mount = "large"`, and keep within 23 cells either way |
| `upright` | `true` if it only stands against walls, with -z at the top |
| `fixtures` | Consoles: `reactor unit`, `life unit`, `repair station`, `medbay`, `depot`, `weapons station`, `drone station`, `arm station`, `suit lockers` |
| `bulk` | Boxes that those take up, `[x, y, z, x, y, z]`, with y away from the wall. Drawn shapes and stores count by themselves |
| `keep` | Boxes that must stay free in front, for whoever works there |

A room can be fitted out if it has shape `room` and no `fixtures`.

Equipment for the outside has `mount = "small"`, `"medium"` or `"large"` instead of `shape`. A face has room for one large item, two medium or four small ones. Storage, cameras and floodlights up to 22 cells either way from the middle also fit inside hangars and rooms, and so do tanks and batteries.

## Systems and stats

| System | Uses |
| --- | --- |
| `helm` | `draw`, `gyro` |
| `reactor` | `power`, `heat`. With `burn` and `fuel` it needs ship fuel too |
| `crafter` | `draw` and `heat`, both only while it is at work. Its `pile` is the tray. `src/craft.rs` has the recipes, and the share of `draw` that each takes |
| `refinery` | `melt` (tonnes of ice a minute), `yield` (% of that which becomes fuel), `icebox` (tonnes of ice it holds), and `draw` and `heat` while it works |
| `solar` | `power`, in full sunlight |
| `battery` | `battery`, `discharge`, `heat` |
| `engine` | `thrust`, `burn`, `draw` while it starts, `power` at full thrust, `heat` |
| `rcs` | `rcs`, `burn`, `draw`, `heat` |
| `tank` | `fuel` |
| `radiator` | `cooling`, `draw` |
| `evaporator` | `cooling`, `burn`, `draw` |
| `weaponsstation` | `battery`, `discharge`. Works every weapon mounted outside |
| `railgun` | `shot`, `rounds`, `heat` |
| `chaingun` | `draw`, `rounds`, `heat` |
| `beam` | `shot` (draw while cutting), `heat`. With `crack` it breaks asteroids instead, 1 being the usual strength |
| `burstrail` | `shot`, `rounds` (one for each slug), `heat` |
| `autocannon`, `artillery`, `fragcannon` | `rounds`, `draw`, `heat`. They share a circuit, CANNONS |
| `pulse` | `shot` (draw during a pulse), `heat` |
| `torpedo` | `rounds`, `draw`, `heat` |
| `pointdefense` | `rounds`, `draw`, `heat` |
| `floodlight` | `draw` |
| `camera` | Feeds a screen at the helm. It looks out along its normal if it is a `CAMERA_DOME`, or else along the hull |
| `repairstation` | `draw`, `heat`. Three repair bots |
| `medbay` | `draw`, `heat`. Heals whoever stands in front of it |
| `lifesupport` | `draw`, `heat`, `fuel`, `rooms` (how many it keeps in air). A `helm` with `rooms` does the same |
| `lifesensor` | Shows where people are after a scan |
| `dronebay` | Keeps and charges a drone, with `draw`. Give it a `cargo door` and a `drone cradle` |
| `viewing` | Screens on every wall without a door, and seats. Needs a `viewing room` on 2 by 2 tiles without ports in front |
| `dronestation` | The desk drones are flown from |
| `defensesensor` | Shows gunners what the point defense of a scanned ship covers |
| `systemsensor` | Lists what a scanned ship is fitted with |

An engine pushes toward its own front, -z. An `rcs` cluster pushes both ways along the face it is mounted on.

`breakers` is how many circuits have a place on the panel of a reactor, 18 at most. Without it, ships with only that reactor cannot fly.

`bits` makes the drills of the whole crew so many % faster, and `pull` draws in loose ore from so many metres away into the compactor and the refinery. `ram` is how much more a part does to whatever the ship runs into with it, and its own ship feels less of that. All three are for equipment without a `system`.

Any module can have `mass`, `toughness`, `fuel`, `battery` and `discharge`. Units: tonnes, MW, MJ, kN, kN m, and kg/s. `heat` and `burn` are at full power. `cooling` is with coolant at 80 °C.

Each stat has a usual spread in the `stats!` table in `src/modules.rs`. Adding a stat is one line there. A run number picks the actual values, the same way every time. Run 0 gives the numbers in the file.

## Drawing

Coordinates are 5 cm cells. In hull modules `[0, 0, 0]` is the middle of the first tile, forward is -z and the outer skin of a room is 28 cells out. In equipment, y = 0 is the first cell above the skin and y points away from the ship.

```toml
draw = [
  { box = [-4, 0, -4, 4, 1, 4], m = "dark" },
  { drum = [0, 5, 4, 5], axis = "z", r = [1.5, 2.6], m = "black", mirror = "z" },
]
```

- `box` lists two opposite corners, both included.
- `drum` gives the center of one end and the length along `axis`. `r` is the radius at each end. `wall` makes it hollow.
- `mirror` reflects across the listed axes. `repeat = [count, x, y, z]` makes copies.
- Later shapes overwrite earlier ones. Material `none` cuts holes.
- Everything has to touch something, or it comes loose in the game.
- Keep small equipment within 10 cells of the middle and medium within 13.

Materials: `white`, `grey`, `dark`, `black`, `orange`, `mint`, `copper`, `glass`, `gloss`, `lamp`, `strip`, `exhaust`, `flood`, `radiator`, `solar`, `metal`, `rock`, `gold`, `none`.

## Storage

```toml
[[module.store]]
size = "medium"
at = [12, -10, -10]      # middle of the first slot
count = [1, 2, 5]        # along x, y, z
step = [0, 20, 21]
holds = ["SHELLS"]       # what is there at launch
# only = "EXTINGUISHER"  # nothing else goes here, and there is no tray, so draw a bracket
# hook = ["up", "port"]  # with `only`: hangs on a bar, facing up from it, with the grip to port
```

A tray is drawn under every slot. Small, medium and large slots are 11, 19 and 29 cells wide. Leave one more cell of height for the tray. A tray has to touch a wall, a shelf or another tray. Inside a room, stay within 23 cells of the middle, and keep |x| + |y| under 41 because the edges are beveled. The power trunk runs along the floor below y = -20.

`pile = [[x, y, z, nx, ny, nz]]` makes a place to stack items of any kind. It gives the lower corner of the first one and how many fit along each axis. Each gets 14 cells each way, and they stand on whatever is drawn just below y. Hull modules and equipment can both have them. See `CARGO_PEN` and `SCRAP_CAGE`.

Loose items are `[[item]]` entries in `items.toml`. `feeds` lists the systems an item reloads, and `rounds` how many it adds. Without `rounds` it fills the weapon. Every item needs a use. Keep them within 14 cells, or they cannot be stacked. `tool` makes it a suit tool: `laser`, `foam`, `saw`, `weld`, `pistol`, `shotgun` or `extinguisher`. `arms` refills guns, `heals` is a medkit, `oxygen` an emergency pack and `charge` a breaching charge, or one for asteroids if it is a `blast` as well. `pocket` lets it go into a pocket. `keep` is the least the depot asks for until the crew changes it. `issue` is how many of an item every ship gets before it leaves port, in free small slots. The game puts one of each tool in a free small slot if no room on the ship `holds` it.
