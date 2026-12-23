# Sources:
#   https://echarts.apache.org/en/option.html#series-bar
#   https://echarts.apache.org/en/option.html#series-bar.barGap
#   https://echarts.apache.org/en/option.html#series-bar.barCategoryGap
#   https://echarts.apache.org/en/option.html#series-bar.barMinHeight
#   https://echarts.apache.org/en/option.html#series-bar.barMaxWidth
#   https://echarts.apache.org/en/option.html#series-bar.barMinWidth
#   https://echarts.apache.org/en/option.html#animationEasing
#   docs/DESIGN.md §6 (reduced motion reduces movement, never snaps)

Feature: Bars stand from the axis in each category
  Bars of one category stand side by side in the middle of its band. Unless the option says, the
  band keeps a gap of 35 % less 4 % for each column, but no less than 15 % (`barCategoryGap`), and
  bars stand a tenth of a bar apart (`barGap: "10%"`), as in ECharts 6. They grow
  from the axis as the chart appears, and move to new values when the data changes. With less
  motion they fade in and out where they stand instead. `barMinHeight` keeps a small value in sight,
  and `barMaxWidth` and `barMinWidth` bound the width the band gives a bar.

  Background:
    Given the demo "Bar" in the light palette

  Scenario: Two series share each band
    Given 1 second passes
    Then the chart shows 14 items
    And the chart describes "items.0.shape" as {"x": 105.3, "y": 167, "width": 23.8, "height": 153}
    And the chart describes "items.7.shape" as {"x": 131.5, "y": 243.5, "width": 23.8, "height": 76.5}

  Scenario: A bar's height is its value on the axis
    Given 1 second passes
    Then the chart describes "items.1" as {"name": "Tue", "value": 200, "seriesName": "Direct"}
    And the chart describes "items.1.shape.height" as 255

  Scenario: Bars grow from the axis as the chart appears
    Given 500 milliseconds pass
    Then the chart describes "items.1.shape" as {"y": 192.5, "height": 127.5}

  Scenario: A changed value moves the bar to it
    Given 1 second passes
    When the demo's "direct.values" becomes [200, 200, 150, 80, 70, 110, 130]
    And 250 milliseconds pass
    Then the chart describes "items.0.shape.height" as 204
    When 300 milliseconds pass
    Then the chart describes "items.0.shape.height" as 255

  Scenario: A hidden series gives its room to the others
    The one column left keeps 31 % of its band as gap.

    Given 1 second passes
    When the legend item "Email" is clicked
    And 1 second passes
    Then the chart shows 7 items
    And the chart describes "items.0.shape.width" as 47.3

  Scenario: A small value beside a large one still shows a bar
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      BarSeries {
          values: [1, 5000]
          barMinHeight: 2
          barMaxWidth: 24
      }
      """
    And 1 second passes
    Then the chart describes "items.0.shape" as {"y": 318, "width": 24, "height": 2}
    And the chart describes "items.1.shape" as {"y": 65, "width": 24, "height": 255}

  Scenario: On an axis turned over, the least height hangs from the top
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {
          inverse: true
      }
      BarSeries {
          values: [1, 5000]
          barMinHeight: 2
      }
      """
    And 1 second passes
    Then the chart describes "items.0.shape" as {"y": 65, "height": 2}
    And the chart describes "items.1.shape" as {"y": 65, "height": 255}

  Scenario Outline: A bar's width is a number of pixels or a part of its band
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      BarSeries {
          values: [10, 20]
          <property>: <width>
      }
      """
    And 1 second passes
    Then the chart describes "items.0.shape.width" as <drawn>

    Examples:
      | property    | width | drawn |
      | barWidth    | 30    | 30    |
      | barWidth    | "25%" | 60    |
      | barMaxWidth | "10%" | 24    |
      | barMinWidth | 200   | 200   |
