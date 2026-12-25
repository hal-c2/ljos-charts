# Sources:
#   https://echarts.apache.org/en/option.html#series-funnel

Feature: A funnel narrows with its values
  Each item is a trapezoid as wide as its value is between min and max, sorted widest first by
  default. Hiding an item in the legend closes the gap it leaves.

  Background:
    Given the demo "Funnel" in the light palette
    And 1 second passes

  Scenario: One trapezoid per item, widest at the top
    Then the chart shows 5 items
    And the chart describes "items.0.name" as "Show"

  Scenario: The tooltip follows its formatter
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      Funnel <br/>Inquiry : 40%
      """

  Scenario: A hidden item leaves the funnel
    When the legend item "Click" is clicked
    And 1 second passes
    Then the chart shows 4 items

  Scenario Outline: A funnel goes down or across
    Given a chart of:
      """qml
      FunnelSeries {
          names: ["Seen", "Bought", "Asked"]
          values: [60, 20, 40]
          orient: "<orient>"
          sort: "<sort>"
          labelVisible: false
          left: "80"
          top: "60"
          right: "80"
          bottom: "60"
      }
      """
    And 1 second passes
    Then the chart describes "items.0" as <first>
    And the chart describes "items.2" as <last>

    Examples:
      | orient     | sort       | first                                                                          | last                                                                             |
      | vertical   | descending | {"name": "Seen", "shape": {"x": 80, "y": 60, "width": 480, "height": 93.3}}    | {"name": "Bought", "shape": {"x": 240, "y": 246.7, "width": 160, "height": 93.3}} |
      | vertical   | ascending  | {"name": "Bought", "shape": {"x": 240, "y": 60, "width": 160, "height": 93.3}} | {"name": "Seen", "shape": {"x": 80, "y": 246.7, "width": 480, "height": 93.3}}    |
      | horizontal | descending | {"name": "Seen", "shape": {"x": 80, "y": 60, "width": 160, "height": 280}}     | {"name": "Bought", "shape": {"x": 400, "y": 153.3, "width": 160, "height": 93.3}} |
