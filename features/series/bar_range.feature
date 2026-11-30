# Sources:
#   https://echarts.apache.org/en/option.html#series-bar
#   https://echarts.apache.org/en/option.html#series-bar.label.position
#   https://echarts.apache.org/en/option.html#series-bar.stack
#   docs/DESIGN.md §2.1 (BarSeries' low and high)

Feature: A bar can carry a range from low to high
  ECharts has no range on a bar; Ljós gives one. A bar's `low` and `high` are drawn as a whisker
  across the bar's end: a line from low to high through the bar's middle with a cap at either end,
  half the bar's width. The value axis reaches every high. A label outside the bar stands past the
  whisker so the two never meet, while a label inside stays in the bar. The tooltip tells the
  range after the value, and a bar with neither low nor high is a plain bar.

  Scenario: A bar's range is a whisker from low to high on the value axis
    The whisker is half the bar's width, centred on it, from 50 to 90 on an axis of 2.55 pixels
    a unit.

    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B", "C"]
      }
      ValueAxis {}
      BarSeries {
          name: "Runs"
          values: [40, 60, 20]
          low: [30, 50, 20]
          high: [55, 90, 20]
      }
      """
    And 1 second passes
    Then the chart describes "items.1" as {"value": 60, "low": 50, "high": 90}
    And the chart describes "items.1.shape" as {"x": 280.8, "y": 167, "width": 110.4, "height": 153}
    And the chart describes "items.1.whisker" as {"x": 308.4, "y": 90.5, "width": 55.2, "height": 102}

  Scenario: Lying down, the whisker runs along the bar's length
    Given a chart of:
      """qml
      ValueAxis {}
      CategoryAxis {
          categories: ["A", "B", "C"]
      }
      BarSeries {
          values: [40, 60, 20]
          low: [30, 50, 20]
          high: [55, 90, 20]
      }
      """
    And 1 second passes
    Then the chart describes "items.1.shape" as {"x": 96, "y": 163.2, "width": 288, "height": 58.7}
    And the chart describes "items.1.whisker" as {"x": 336, "y": 177.8, "width": 192, "height": 29.3}

  Scenario: A bar with neither low nor high has no whisker
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {}
      BarSeries {
          values: [40, 60]
      }
      """
    And 1 second passes
    Then the chart describes "items.1" as {"value": 60}
    And the chart describes "items.1.whisker" as null

  Scenario: A label at the bar's end stands past its high
    The whisker ends at 528, so the label starts its 5 pixels past there, not past the bar's 384.

    Given a chart of:
      """qml
      ValueAxis {}
      CategoryAxis {
          categories: ["A", "B", "C"]
      }
      BarSeries {
          values: [40, 60, 20]
          low: [30, 50, 20]
          high: [55, 90, 20]
          labelVisible: true
          labelPosition: "right"
      }
      """
    And 1 second passes
    Then the chart describes "items.1.label" as {"text": "60", "x": 533, "y": 192.5, "align": "left"}

  Scenario: The tooltip tells the range after the value
    Given a chart of:
      """qml
      Tooltip {
          trigger: "item"
      }
      CategoryAxis {
          categories: ["A", "B", "C"]
      }
      ValueAxis {}
      BarSeries {
          name: "Runs"
          values: [40, 60, 20]
          low: [30, 50, 20]
          high: [55, 90, 20]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      Runs
      B 60 (50–90)
      """
