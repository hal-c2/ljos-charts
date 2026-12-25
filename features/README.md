# Behaviour of Ljós Charts

What a chart does for the person using it and for the app that shows it, written in Gherkin as
[ljos-ui's `features/`](https://github.com/hal-c2/ljos-ui/tree/main/features) are. Each scenario runs
on the desktop and on the web, from the same demo files, with the same steps: a scenario that passes
on one and fails on the other is a difference between them.

```sh
mise run features                         # every file, both platforms
node features/run.mjs --platform native features/components/tooltip.feature
node features/run.mjs -n "slider"         # scenarios whose name has "slider"
```

| Directory | Covers |
|---|---|
| `series/` | each series type: what it draws, what its items say, how it moves |
| `components/` | axes, grid, legend, tooltip, labels, dataZoom, dataset, the keyboard, screen readers |
| `themes/` | light and dark from the app's palette, and a theme of the app's own |

## Writing rules

- The reader is someone who writes ECharts options. Option, series, item, axis and event are fine words.
- A scenario starts with its chart: `Given the demo "Line"`, or `Given a chart of:` and the
  chart's elements (series, axes, components) as QML in a doc string. Add `in the dark palette`
  or `with less motion` for the person's preferences.
- Time is written "1 second passes" or "500 milliseconds pass".
- Point at things by what they are (`item 2 of series 0`, `the legend item "Email"`, `the grid`,
  `the slider's start handle`), never by pixels.
- Observe what the person sees and what the app is told: the tooltip's text, the events, the
  chart's description (`describe()`: axes and their ticks, the legend, the sliders, each item with its
  value and colour), the cursor, what a screen reader is told, a warning in the log.
- One behaviour per scenario. Use a `Scenario Outline` instead of copies.
- Every file starts with a `# Sources:` block naming the ECharts documentation it follows.
- `@native-only` and `@web-only` mark the rare scenario that is about one platform.
