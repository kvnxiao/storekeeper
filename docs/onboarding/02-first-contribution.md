# First Contribution

Where to make changes for the common tasks. Follow the shape of the existing code in each place rather than the outline here; the closest existing game or component is the best template. The [architecture overview](../architecture/01-overview.md) and the documents it links define the terms used here, such as resources, API providers, registries, and state modules.

## Adding a New Game

Adding a game for an existing provider changes both the backend and the frontend but does not change shared logic. Registries, polling, notifications, and state work with any game that implements the game client traits in `storekeeper-core`. A new provider also needs the additions to shared code listed in step 2.

**Backend**

1. **New crate**: `storekeeper-game-{name}`, added to the workspace members, with a client module and a resource enum.
   - A HoYoLab game implements `HoyolabGame` from `storekeeper-client-hoyolab` on a unit type: its game identifier, its note URL for a region, its response type, and `build_resources`. The crate exports the unit type, the response type, and a `{Game}Client` alias for `HoyolabGameClient<{Game}>`, as `storekeeper-game-hsr` does. The response type must be public because the trait names it.
   - A game from another provider implements `GameClient` from `storekeeper-core` itself, as `storekeeper-game-wuwa` does.
2. **API client**: if the provider is new, add a `storekeeper-client-{provider}` crate for authentication and requests. Otherwise reuse the existing provider client. A new provider also needs these additions to shared code:
   - Add a `failure_kind` method to its error type that returns whether a failure means rejected credentials, a temporary problem, or something unexpected (see [04-data-flow.md](../architecture/04-data-flow.md)). Then add a branch for that error type in `storekeeper-app-tauri/src/fetch_status.rs`; without it, every failure from the provider is reported as unexpected.
   - Add the provider's games to the credential-change handling in `storekeeper-app-tauri/src/config_diff.rs`, so saving new credentials allows a new rejected-credentials notification.
   - Add a `notification_{provider}_credentials_rejected` message to every locale file. The OS notification and the game's dashboard alert both show it.
3. **Resources**: map the API response into the shared resource shapes, wrapped in the tagged resource enum for the game, in a `build_resources(response, now)` function. Add the matching resource identifiers used as config keys.
   - Declare the response type with the field names and raw values the third-party API sends. `build_resources` selects the values the app keeps.
   - Declare each field the app does not read yet as an `Option` marked `#[expect(dead_code, reason = "...")]`, so a response without it still parses. When the app reads no field of a nested object, mark the object's struct instead, and declare its fields with the types the API sends.
   - Read each field that counts seconds until an event, such as the time until stamina is full, as a `Seconds` from `storekeeper-core`, which accepts a number or a string of digits. Convert the count into an instant with `seconds_after`, which adds it to the `now` that `build_resources` receives, so fixture tests can check exact timestamps.
4. **Identity**: add the game to the game identifier enum and to its provider grouping. The grouping is what gives the game correct rate limit behaviour.
5. **Config**: add the game config section and its defaults, including whether it supports daily rewards.
6. **Registration**: register the client from config in the Tauri client factory.

**Frontend**

7. **Module**: add `frontend/src/modules/games/{name}/` with a section component and its resource selectors. Wrap the section's cards in the shared dashboard game section, which shows the game's name, its daily reward claim status, and its latest fetch failure.
8. **Wiring**: render the section on the dashboard and add a settings section for it. Reuse the shared game settings section if the game config matches an existing provider shape.
9. **Config mirror**: mirror the new config section in the settings types, snake_case, matching the Rust names exactly.

**Shared**

10. **Locale strings**: add the game name and one entry per resource to every file in `locales/`. Both the backend and the frontend read them.
11. **Icons**: add resource icons under `frontend/public/` and register their paths with the other per-resource metadata.

## Adding a Resource to an Existing Game

1. Extend the API response and map the new field into a resource variant.
2. Add the matching resource identifier so it can be tracked and configured.
3. Add its locale entry and icon.
4. Render it from the game section component using the shared resource cards.

## Working with the Frontend

Read the [`solidjs-rules`](../../.claude/skills/solidjs-rules/) skill from `.agents/skills/` or `.claude/skills/` before touching frontend code; it covers reactivity, component conventions, state architecture, data fetching, forms, i18n, and testing. The short version:

- Business state and logic go in state modules, not components. Components read accessors and render.
- Server state stays in the query cache. Modules export query and mutation options; components consume them.
- Values derived from elapsed time read the app-wide tick instead of starting their own timer.
- Use the shared UI kit and Kobalte primitives before writing new markup, and `tv()` variants for styling.
- File names follow the `<module>.<type>.ts` convention in [02-directory-structure.md](../architecture/02-directory-structure.md).

For Rust, read the [`rust-rules`](../../.claude/skills/rust-rules/) skill from `.agents/skills/` or `.claude/skills/`.

## Checklist Before Submitting

- [ ] `just fix` passes (Rust linting and formatting)
- [ ] `just fix-web` passes (frontend linting, formatting, type checking)
- [ ] `just test` passes
- [ ] `just doc` passes (Rust documentation builds without rustdoc warnings)
- [ ] `just test-web` passes
- [ ] No `unwrap()` or `expect()` outside tests
- [ ] Error types use `thiserror` with descriptive messages
- [ ] New public APIs have documentation comments
