# Sources:
#   https://echarts.apache.org/en/option.html#dataZoom-inside
#   https://echarts.apache.org/en/option.html#dataZoom-slider
#   https://echarts.apache.org/en/option.html#dataZoom-slider.startValue
#   https://echarts.apache.org/en/api.html#events.datazoom
#   https://echarts.apache.org/en/api.html#action.dataZoom.dataZoom
#   https://echarts.apache.org/handbook/en/how-to/interaction/coarse-pointer/

Feature: dataZoom shows a window of the data
  An inside dataZoom zooms with the wheel and pans with a drag over the grid. A slider under the
  grid shows the same window: its handles move each end and dragging its middle moves the whole
  window. Both tell the app of the window as percentages of the data.

  Background:
    Given the demo "DataZoom"
    And 1 second passes

  Scenario: The window starts where the option puts it
    Then the method "zoomWindow" of the chart with 0 answers [20, 60]
    And the chart describes "sliders.0" as {"start": 20, "end": 60}
    And the chart describes "axes.0.ticks.0" as "D41"

  Scenario: Turning the wheel away from the person zooms in about the pointer
    When the wheel turns 1 notch away from the person over the grid
    Then the last event is "datazoom"
    And the chart describes "sliders.0" as {"start": 24, "end": 56}

  Scenario: Turning the wheel towards the person zooms out
    When the wheel turns 1 notch towards the person over the grid
    Then the chart describes "sliders.0" as {"start": 15, "end": 65}

  Scenario: Dragging over the grid pans the window and keeps its width
    When the grid is dragged by -120 pixels
    Then the last event is "datazoom"
    And the chart describes "sliders.0" as {"start": 30, "end": 70}

  Scenario: Dragging the slider's start handle moves only the start
    When the slider's start handle is dragged by 48 pixels
    Then the chart describes "sliders.0.end" as 60
    And the chart describes "sliders.0.start" as 30

  Scenario: Dragging the slider's window moves both ends
    When the slider's window is dragged by -48 pixels
    Then the chart describes "sliders.0" as {"start": 10, "end": 50}

  Scenario: The window never leaves the data
    When the slider's window is dragged by -400 pixels
    Then the chart describes "sliders.0" as {"start": 0, "end": 40}

  Scenario: The app can set the window as the dataZoom action does
    When the method "zoomTo" of the chart is called with 0, 50, 75
    Then the chart describes "sliders.0" as {"start": 50, "end": 75}
    And the method "zoomWindow" of the chart with 0 answers [50, 75]
    And the last event has "start" 50

  Scenario: A window can be given in the axis's own values
    Given a chart with the option:
      """json
      {
        "xAxis": { "type": "category", "data": ["A", "B", "C", "D", "E"] },
        "yAxis": {},
        "dataZoom": [{ "type": "slider", "startValue": "B", "endValue": 3 }],
        "series": [{ "type": "bar", "data": [1, 2, 3, 4, 5] }]
      }
      """
    And 1 second passes
    Then the chart describes "axes.0.ticks" as ["B", "C", "D"]
    And the chart describes "sliders.0" as {"start": 25, "end": 75}

  Scenario: A window given by value goes on in percent once it is moved
    Given a chart with the option:
      """json
      {
        "xAxis": { "type": "value" },
        "yAxis": {},
        "dataZoom": [{ "type": "inside", "startValue": 0, "endValue": 5, "filterMode": "filter" }],
        "series": [{ "type": "scatter", "data": [[0, 1], [10, 2], [20, 3]] }]
      }
      """
    And 1 second passes
    Then the method "zoomWindow" of the chart with 0 answers [0, 25]
    When the wheel turns 1 notch towards the person over the grid
    Then the method "zoomWindow" of the chart with 0 answers [0, 31.25]
