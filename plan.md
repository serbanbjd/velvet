1. **Define `AppView` Enum and Update `Workspace`**
   - Add an `AppView` enum with variants `Collections` and `Environments`.
   - Update `Workspace` state to include `active_view: AppView` (default `Collections`) and `selected_env_index: Option<usize>`.

2. **Update `Sidebar` Component**
   - Add sections for "Collections" and "Environments" menu items to match the design syntax and image.
   - When "Environments" is active, render the list of environments from `app_data.read().environments`.
   - Add click handlers to toggle the active environment and select it for editing (updating `Workspace.selected_env_index`).
   - Add a "New Environment" button.

3. **Update `App` Layout to Conditionally Render Views**
   - In `App`, read `workspace.read().active_view`.
   - If `Collections`, render `TabList`, `Workbench`, and `ResponseViewer`.
   - If `Environments`, render the `EnvironmentManager` component.

4. **Implement `EnvironmentManager` Component**
   - Create the `EnvironmentManager` component matching the provided HTML/CSS design (Tailwind classes).
   - Read the currently selected environment from `Workspace` and display its variables.
   - Render the table of variables (Key, Value, etc.). Since the current `Environment` struct uses a `HashMap`, we will iterate over it and allow editing keys and values, adding new variables, and deleting variables.
   - Update `app_data` on save or instantly on edits. We will add an empty row for adding new variables.

5. **Update Lucide Icons to match Design**
   - Incorporate `lucide-rust` (or the provided material symbols if required) for the design elements. Wait, the reference HTML uses `Material Symbols Outlined`. We will use `lucide-rust` as per the project's preferences (from memory: "Lucide icons (via `lucide-rust`)"). The design HTML uses Material Symbols, but memory says "Lucide icons". I'll map the Material icons to Lucide icons.

6. **Pre-commit Checks**
   - Ensure the code compiles and `dx bundle` works. Check against AGENTS.md requirements.
