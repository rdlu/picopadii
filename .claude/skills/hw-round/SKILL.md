---
name: hw-round
description: Run a hardware round on the pad - flash a build from main, check that the pad came back with its settings, give the owner the test steps, and record the results in the rounds page. Use after a change is merged and the owner OKs a round.
---

# A hardware round

The owner OKs the round first. The OK covers the flashes of this round.

1. **Before the flash.**
   - Make sure the gamepadii session is not in a live test on the pad.
     If it said it started one, wait for its "finished" message.
   - Record the settings: `mise run pad:get`. Keep the output.
2. **Build.** On `main`, each as its own command; stop at the first
   failure: `mise run check:changed`, then `mise run uf2:default` (or
   `mise run uf2` when the round needs a test build). The full gates
   (`check`, `firmware`, `uf2`) run only at a milestone.
3. **Flash.** `mise run --yes pad:flash` (or with a UF2 path for a test
   build). It puts the pad into BOOTSEL, flashes, and waits for the
   pad's `Hello`. If padctl cannot find the pad (learn mode, or an old
   build without the channel), ask the owner to hold S1 + S2 (Back + Start) at
   plug-in, then run the flash again.
4. **After the flash.** `mise run pad:get` again and compare with step 1.
   The settings must be the same. A difference is a bug: say so.
5. **The steps.** Give the owner the round's steps from the rounds page
   (`docs/maintenance-rounds.md`, or the current milestone's page): numbered,
   short, with what to expect. For a step that needs the PC (a
   `pad:set`), say "tell me when ready" and run it at the owner's word.
6. **Writes to the pad** (`pad:set`, `padctl revert`) only inside the
   round's steps. Put back any setting that a step changed, at the end.
7. **Record.** Add the results to the rounds page: a table of step and
   result (pass, or fail with what the owner saw). Commit as
   `Docs: round N, <what passed>`.

A failure: do not guess. Ask for the one detail that splits the causes
(what the screen shows, which Device Manager entry), then fix.
