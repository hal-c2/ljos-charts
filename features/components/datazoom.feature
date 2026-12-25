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
    Then the last event is "zoomed"
    And the chart describes "sliders.0" as {"start": 24, "end": 56}

  Scenario: Turning the wheel towards the person zooms out
    When the wheel turns 1 notch towards the person over the grid
    Then the chart describes "sliders.0" as {"start": 15, "end": 65}

  Scenario: Dragging over the grid pans the window and keeps its width
    When the grid is dragged by -120 pixels
    Then the last event is "zoomed"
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
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B", "C", "D", "E"]
      }
      ValueAxis {}
      DataZoom {
          kind: "slider"
          endValue: 3
          startCategory: "B"
      }
      BarSeries {
          values: [1, 2, 3, 4, 5]
      }
      """
    And 1 second passes
    Then the chart describes "axes.0.ticks" as ["B", "C", "D"]
    And the chart describes "sliders.0" as {"start": 25, "end": 75}

  Scenario: A window given by value goes on in percent once it is moved
    Given a chart of:
      """qml
      ValueAxis {}
      ValueAxis {}
      DataZoom {
          kind: "inside"
          startValue: 0
          endValue: 5
          filterMode: "filter"
      }
      ScatterSeries {
          xValues: [0, 10, 20]
          values: [1, 2, 3]
      }
      """
    And 1 second passes
    Then the method "zoomWindow" of the chart with 0 answers [0, 25]
    When the wheel turns 1 notch towards the person over the grid
    Then the method "zoomWindow" of the chart with 0 answers [0, 31.25]

  Scenario: A window in percent on a value axis is of what the axis would show
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {
          id: amount
      }
      DataZoom {
          kind: "inside"
          axis: amount
          start: 50
          end: 100
          filterMode: "none"
      }
      LineSeries {
          values: [20, 60]
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks.0" as 30

  Scenario Outline: The wheel zooms as far as it is let
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B", "C", "D", "E"]
      }
      ValueAxis {}
      DataZoom {
          kind: "inside"
          <option>
      }
      BarSeries {
          values: [1, 2, 3, 4, 5]
      }
      """
    And 1 second passes
    When the wheel turns 9 notches away from the person over the grid
    Then the method "zoomWindow" of the chart with 0 answers <window>

    Examples:
      | option                    | window   |
      | minSpan: 60               | [20, 80] |
      | disabled: true            | [0, 100] |
      | zoomOnMouseWheel: false   | [0, 100] |
