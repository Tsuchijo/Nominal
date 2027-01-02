# Making encounters

Every `.toml` file in this folder is one scenario: the ships in it, who is aboard, what
they say, and what happens when. There is no code to write. Add a file and it is in the
game with the next build.

## The quick way

```sh
cargo run --release --locked -- --workshop
```

This opens a page in your browser with a form for everything below. It checks as you
type, saves to this folder, and has buttons to play the scenario from any stage and to
open ships in the shipyard. `Copy a prompt for Claude` saves your work and gives you a
prompt to paste, so you can write down the idea and the dialogue and leave the wiring to
Claude. Put whatever the form has no place for into the notes.

| Command (after `cargo run --release --locked --`) | What it does |
| --- | --- |
| `--workshop` | The page in the browser. Ctrl-C ends it |
| `--scenarios` | Lists all scenarios and everything that is wrong with them |
| `--scenario raiders` | Plays one right away, with your own ship |
| `--scenario raiders@fight` | The same from a stage. F5 begins again |
| `--ships` | Lists the ships and the rooms in them |
| `--yard scout` | Opens a ship in the shipyard. ENTER saves the file |

These read the files as they are now, so nothing has to be built again after a change.
The game that others play has the files built in. A friend needs the same build.

## A whole scenario

```toml
title = "Toll"                       # up to 28 letters
summary = "Somebody wants money."    # up to 116, for the task board
notes = "For whoever works on this. The game ignores it."

[start]
kind = "ambush"      # see below
chance = 0.3         # for each trip. An ambush has less on one shorter than 6 AU
after = 1            # trips the crew has to have made first
repeat = true        # may come up again
# For kind = "board" only:
# brief = "3 t of ice in one piece"  # up to 30 letters, next to what it pays
# faction = "Mining guild"           # who it is for, up to 14 letters
# needs = "guild_core"               # only once that one has been won

[[site]]             # a ship or place that the crew comes to
id = "ship"
name = "Toll Keeper"
ship = "armed_raider" # ships/armed_raider.txt
side = "wary"
crew = 4
at = [40, 8, -200]   # metres right, up and back from the crew. -200 is ahead

[[stage]]            # the first one is where it begins
id = "hail"
task = "Answer the call at the sensor station"
go = "ship"          # where it goes on. The map marks it
mark = "Toll Keeper's demand" # what the map calls it. The title if it is left out

[[talk]]
id = "pay_up"
who = "Toll Keeper"  # the id of a person, or any name
text = "2000 credits, or we open fire."

[[talk.option]]
text = "Here"
do = [{ fine = 2000 }, { win = "They wave you through" }, "leave"]

[[talk.option]]
text = "No"
do = ["hostile"]

[[rule]]             # what happens by itself
stage = ["hail"]
when = [{ after = 3 }]
do = [{ call = "pay_up" }]

[[rule]]
when = [{ any = ["beaten", "leaving"] }]
do = [{ fail = "No toll today" }]
```

## The parts

**start.kind**

| Kind | Begins |
| --- | --- |
| `ambush` | On the way to somewhere else. The crew stops at the site of the first stage, facing where it was going, so `at` with -200 is right in the way. The ring is 400 m out, and hostile ships within 500 m make leaving take 20 seconds |
| `signal` | About ten seconds after a trip, never at a station or a depot, and away from other scenarios. Usually with a call |
| `item` | When somebody picks up `item`. The `ships` listed carry it, with `chance` |
| `board` | When the crew takes it off the contracts board of a station. Up to two hang there at a time, different ones after each trip. The board shows the title and `brief`, the `faction` it is for in a column of its own, and the most that any `pay` in the file pays, so leave other rewards out of the text until they have it. One that fails can be taken again, and one that was won only with `repeat` |
| `always` | With the game, and it never ends. For people at the station |
| `manual` | Only from another scenario, with `{ start = "name" }` |

**site** also has:

- `side`: `hostile` shoots at once, `wary` (usual) is peaceful until attacked, `friendly`
  never fights.
- `state`: `running` (usual), `disabled` (no power, but whole) or `wreck` (full of holes,
  free to take apart).
- `crew`: how many people are aboard, up to 12. `skill`: `regular` or `veteran`.
- `rock = true`: built into an asteroid with a tunnel to its airlock. No weapon gets
  through, only drills and charges. Its ship needs an airlock and no engine. With
  `buried = true` its tunnel has caved in, and somebody has to dig first. Keep such a place
  small: 3 tiles across with the airlock on the side, and 4 long.
- `rocks = [{ of = "ice", size = 80, at = [0, 10, -90] }]`: asteroids around it, `of` rock,
  metal, ice or gold, with a radius in cells of 5 cm. `heart = { of = "gold", t = 1.5 }`
  hides one lump of something else inside. They count as ships for the limit of seven. A
  site without `ship` is the first of its asteroids, and that one needs no `at`.
- `dry = true`: no fuel in its tanks, though everything but the engines works.
- `with = ["other", "third"]`: sites that are in the same place, so there can be up to
  seven ships besides the crew's. The stage's `go` names the first of them. Put them at
  least 45 m apart; fights begin better at 200 m and more.
- `team = "name"`: ships of one team fight as soon as one of them is attacked.
- `gold`, `items`: cubes of gold and other things in its racks.
- `bounty`: paid when its crew is beaten. `turn`: degrees to the left.

**person**: a name for one of the crew of a site, or for somebody `at = "station"`.
`room` is the name of a room from `--ships`, or of something that rents a unit, such as
`MINING GUILD`. Then they are only at the stations that have it. `talk` lists what they say when spoken to
with F; the first one whose `if` holds is used. `stages` limits when somebody is there.

**stage**: `task` is what the crew reads, up to 84 letters. `go` is a site or `"station"`,
which means any station, but not a fuel depot. The map marks it, but the crew charts its
own course. A site is within the range of the station where the crew took the task, or
close to where they were when it began. It stays there, and the task fails if the crew
goes to another system before the stage is over. `mark` is what the map calls that site,
up to 32 letters, and later stages with the same `go` keep it. Name it after what the crew
knows, such as "Captain Oda's distress call". A stage without `go` ends the task when the
crew leaves the site.

Three more, all optional, tell the crew how they are doing. They are under the task in the
visor and in the objectives on the map:

- `need = { ore = { of = "metal", t = 10 } }`: how much it takes, as `ore`, `piece` or
  `fuel`. It shows what they have of it. If it fails, so does the message about it.
- `limit = 480`: a countdown in seconds. It stops during trips. It only shows the time, so
  add a rule with `{ after = 480 }` that does something.
- `fails = "you leave without it"`: what spoils it, after the words "fails if", up to 44
  letters. If a rule of the stage fails it with `"leaving"`, the exit ring warns the crew.

A place on the map is only somewhere to go. The crew reads `task` while they are there, and
elsewhere only once they have something in hand to finish: after they have been to one
site and `go` is another one, or a station.

**talk**: `text` has up to 270 letters, and up to 4 options of 56 letters. There can be
8 in the file if some have an `if`; the first 4 that apply show. `do` happens
as soon as it is said. An option can have `to` (the next talk), `if` and `do`. Without
`to` the talk ends. The same talks work over the radio and face to face.

**rule**: happens once each time one of its stages begins, as soon as everything in
`when` holds. Without `stage` it counts in all of them. Rules are looked at in order.

## Conditions, for `when` and `if`

| Condition | Holds when |
| --- | --- |
| `{ after = 10 }` | the stage began so many seconds ago. Trips do not count |
| `{ at = "site" }` | the crew's ship is there |
| `"docked"` | it is in its berth at the station |
| `"disarmed"` | no gun on the crew's ship has power, not even to start. Point defense does not count |
| `{ near = 150 }`, `{ far = 400 }` | the nearest ship is that close, or no ship is closer than that, in metres |
| `{ near = { ship = "site", m = 150 } }` | the same for one ship |
| `{ unanswered = 40 }` | a call has been ringing for so long |
| `{ heard = "talk" }` | that has been said |
| `{ flag = "name" }` | the flag is set |
| `"attacked"` | the crew hurt them or their ship during peace |
| `"beaten"` | nobody of all who fought here can fight any more |
| `{ beaten = "site" }` | that ship is beaten. Also counts for friendly ones |
| `{ gone = "site" }` | that ship has flown away |
| `"boarded"`, `"returned"`, `"lost"` | those sent across are aboard, back home, or dead |
| `"riding"` | passengers are aboard |
| `"aboard"` | somebody of the crew is aboard one of the ships here |
| `{ holding = "ITEM" }` | somebody has it in hand |
| `{ dead = "person" }` | they are dead |
| `"running"` | the crew's ship makes for the ring: 50 m closer to it than where it arrived, and faster than 8 m/s |
| `"leaving"` | the crew leaves the site |
| `{ ore = { of = "metal", t = 12 } }` | so many tonnes are aboard the crew's ship or in the bay of the station, all together |
| `{ piece = { of = "gold", t = 1.2 } }` | the same, in one piece |
| `{ fuel = { ship = "site", t = 6 } }` | that ship has so many tonnes in its tanks |
| `{ done = "scenario" }`, `{ active = "scenario" }` | another scenario has been won, or is going on |
| `{ unlocked = "ID" }` | the crew is cleared for a module or item that is `locked` |
| `{ not = ... }`, `{ any = [...] }` | the opposite, or at least one of them |

## Effects, for `do`

| Effect | What happens |
| --- | --- |
| `{ stage = "id" }` | the next stage begins |
| `{ call = "talk" }`, `"hang_up"` | somebody calls over the radio, or stops |
| `{ notice = "text" }` | a line in every visor, up to 90 letters |
| `"hostile"`, `"calm"` | the ships here attack, or stop |
| `{ board = { crew = 2, trips = 2 } }` | people come across and carry things off, one each time |
| `{ ride = 2 }`, `"disembark"` | people come across as passengers, or leave the ship |
| `"approach"`, `"hold"`, `"leave"` | the ships here come close, stay, or fly off for good |
| `{ join = "site" }` | one more ship comes, with those it is there `with`. `at` counts from the crew's ship |
| `{ arrive = "site" }` | another ship takes the place of the first one here |
| `{ pay = 9000 }`, `{ fine = 2000 }` | credits |
| `{ give = "ITEM" }`, `{ take = "ITEM" }` | an item appears by the crew, or goes |
| `{ hand_in = { of = "metal", t = 12 } }` | so much ore goes to whoever asked for it, the largest pieces first |
| `{ unlock = "ID" }` | the crew is cleared for a `locked` module or item for the rest of the run |
| `{ flag = "x" }`, `{ unflag = "x" }` | something to remember |
| `{ start = "scenario" }` | another scenario begins |
| `{ win = "text" }`, `{ fail = "text" }` | it is over. Up to 210 letters, which everybody reads as a message from the `faction` |

## Many ships

Several ships are in one place when a site lists others in `with`, or when they come later
with `join`. `convoy.toml`, `scavengers.toml` and `guild_claim.toml` are examples.

Everything about "the ship here" can name one: `{ beaten = "escort" }`,
`{ aboard = "escort" }`, `{ hostile = "escort" }`, `{ leave = "escort" }`,
`{ board = { ship = "escort", crew = 2 } }`, `{ ride = { ship = "escort", crew = 1 } }`.
The same goes for `attacked`, `boarded`, `returned`, `lost`, `calm`, `approach` and
`hold`. As a plain word, a condition holds for any of the ships and an effect is for all of
them. `board` and `ride` are for the first ship if none is named.

Hostile ships go for whoever is nearest: the crew, or a friendly ship. Friendly ships that
have a gunner shoot back, and wary ones stay out of it. A friendly ship can be lost, so
think about `{ beaten = "that ship" }`.

## Mining

The jobs of the miners' guild, `guild_*.toml`, are examples of all of this. They are on the
board of every station. `mining_guild.toml` has its rep, who is only at the first station and
whose words are still a placeholder. A crew that blows everything up must not be left with a
job that it cannot finish: leaving without enough should fail it, with a message that says so.

## Looks

A ship file can say how it looks with a line `!STYLE raider`, and what is built around a
station with `!WORKS outpost`. The workshop sets both, with P and O. See Looks in the
main README.

## Good to know

- At most seven ships can be in one place besides the crew's. With `arrive` the one that
  was there first is left as a drifting wreck without anybody aboard.
- Whoever leaves a site and comes back finds it as it was in the beginning, but the stage is
  still the same. If something has to happen again, such as people coming across, go back a
  stage on `"leaving"`.
- People only go across when the ships are within 130 m of each other. `"approach"`
  brings a ship with power close. For a `disabled` one, put the site near enough.
- Ships whose people go across need an `AIRLOCK`. The check says so if there is none.
- Whoever is attacked while peaceful fights back by itself. Add a rule for `"attacked"`
  so that the task changes too.
- Give every scenario a `win` or a `fail`, also for a crew that never answers and for one
  that flies away. After a trip it waits until the crew has arrived.
- Keep tasks and messages to what happened or what to do. A `fail` says what went wrong, and
  not that there is no pay or that the job is on the board again. A task does not say that
  the place is on the map or that the ring is the way out.
- Pay on the scale of the rest of the game: a wreck or a bounty brings in 10 000 CR and
  more.
- At most five tasks are on the board at once.
- Items are in `modules/items.toml`, ships in `ships/`.
- `cargo test --release --locked scenarios` plays every stage of every scenario for a
  while, new ones too. A scenario does not need a test of its own.

What the format cannot do goes into the game itself: a condition is a line in `Cond` and
an effect one in `Act`, both in `src/quest.rs`, and `src/story.rs` says what they do.
Everything in there has to come out the same on both computers.
