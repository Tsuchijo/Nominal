---
name: scenario
description: Add or change an encounter, quest, dialogue, NPC or NPC ship in Nominal. Use when the user describes a scenario, asks to finish one from the workshop, or wants new people, radio calls or tasks in the game.
---

# Making a scenario

1. Read `scenarios/README.md`. It has the whole format. Read the file in `scenarios/`
   that is closest to what is asked for, and copy its shape.
2. If the user has begun a file in the workshop, their `notes` say what they want. Keep
   the dialogue they wrote word for word. Fill in what is missing, and leave the notes in.
3. Write `scenarios/<name>.toml`. Settle these before you call it done:
   - What if nobody answers the call? (`unanswered`)
   - What if the crew attacks during peace? (`attacked`)
   - What if the crew flies away? (`leaving`, or a stage without `go`)
   - What if the people who went across die? (`lost`, `not = "riding"`)
   - With several ships (`with`, `join`): what if a friendly one is lost? Which one does
     each condition and effect mean?
   - Does every branch reach a `win` or `fail`?
4. For a new ship, copy the closest one in `ships/` and change it a line at a time.
   `--ships` names the first line that does not fit. People need an `AIRLOCK` to go
   across, and a ship that flies needs to pass `--yard` without a complaint.
5. Check: `cargo run --release --locked -- --scenarios` must end with "Nothing wrong with
   any of them."
6. Add a play-through to `tests/scenarios.rs` for each branch that matters, using the
   helpers there (`start`, `say`, `wait`, `travel`, `beat`), and run
   `cargo test --release --locked --test scenarios`. Test what happens, never how hard,
   strong or well paid something is.
7. Tell the user how to try it: `cargo run --release --locked -- --scenario <name>`, or
   `<name>@<stage>` for a later part.

If the format cannot do what is asked, add a condition to `Cond` or an effect to `Act` in
`src/quest.rs`, check it in `Check::cond` or `Check::act`, make it work in `holds` or
`perform` in `src/story.rs`, add it to `CONDS` or `ACTS` in `src/workshop.html`, and to
the tables in `scenarios/README.md`. The game runs in lockstep on two computers: no
clocks, no random numbers other than from the seed, and no order of hash tables.
