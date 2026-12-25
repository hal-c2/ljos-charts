# Sources:
#   https://echarts.apache.org/en/option.html#series-pie
#   https://echarts.apache.org/en/option.html#series-pie.radius
#   https://echarts.apache.org/en/option.html#series-pie.startAngle

Feature: A pie gives each item its share of the circle
  Sectors go clockwise from the top, each as wide as its share of the sum. The radius and the
  centre are pixels or percentages of the chart; two radii make a ring. A hidden item gives its
  share to the others.

  Background:
    Given the demo "Pie" in the light palette
    And 1 second passes

  Scenario: Each item takes its share, clockwise from the top
    Then the chart shows 5 items
    And the chart describes "items.0.shape" as {"cx": 320, "cy": 220, "r0": 80, "r1": 140, "startAngle": -90, "endAngle": 29.9}
    And the chart describes "items.4.shape" as {"startAngle": 235.7, "endAngle": 270}

  Scenario: The pointer on a sector tells its value
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      Access from
      Direct 735
      """

  Scenario: A formatter can tell the share
    Given a chart of:
      """qml
      Tooltip {
          trigger: "item"
          formatter: "{b}: {d}%"
      }
      PieSeries {
          names: ["Tea", "Cake"]
          values: [1, 3]
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      Cake: 75%
      """

  Scenario: A hidden item gives its share to the others
    When the legend item "Search" is clicked
    And 1 second passes
    Then the chart shows 4 items
    And the chart describes "items.0" as {"name": "Direct", "shape": {"startAngle": -90, "endAngle": 36.1}}

  Scenario: The sectors sweep in as the chart appears
    Given the demo "Pie" in the light palette
    And 500 milliseconds pass
    Then the chart describes "items.4.shape.endAngle" as 90

  Scenario Outline: A pie that ends before the full circle goes the way it is told
    The end is where the last sector stops going that way, however far round it is.

    Given a chart of:
      """qml
      PieSeries {
          names: ["Tea", "Cake"]
          values: [1, 2]
          startAngle: 90
          endAngle: 180
          clockwise: <clockwise>
      }
      """
    And 1 second passes
    Then the chart describes "items.0.shape" as <tea>
    And the chart describes "items.1.shape" as <cake>

    Examples:
      | clockwise | tea                                   | cake                                   |
      | true      | {"startAngle": -90, "endAngle": 0}    | {"startAngle": 0, "endAngle": 180}     |
      | false     | {"startAngle": -120, "endAngle": -90} | {"startAngle": -180, "endAngle": -120} |

  Scenario: An item of nothing still has its place
    Given a chart of:
      """qml
      PieSeries {
          names: ["Tea", "Cake", "Scones"]
          values: [0, 1, 9]
          minAngle: 20
      }
      """
    And 1 second passes
    Then the chart describes "items.0" as {"name": "Tea", "shape": {"startAngle": -90, "endAngle": -70}}
    And the chart describes "items.1.shape" as {"startAngle": -70, "endAngle": -36}
