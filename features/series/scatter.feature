# Sources:
#   https://echarts.apache.org/en/option.html#series-scatter
#   https://echarts.apache.org/en/option.html#series-scatter.symbolSize

Feature: Scatter places each point at its two values
  A point of a scatter series is a pair of values, on two value axes. Its symbol is as big as
  `symbolSize`; the pointer resting on it tells its values.

  Background:
    Given the demo "Scatter" in the light palette
    And 1 second passes

  Scenario: Both axes span the points
    Then the chart describes "axes.0.ticks" as [0, 3, 6, 9, 12, 15]
    And the chart describes "axes.1.ticks" as [3, 4, 5, 6, 7, 8, 9]
    And the chart shows 10 items of series 0
    And the chart shows 12 items of series 1

  Scenario: A point is at its values and its symbol's size
    Then the chart describes "items.0" as {"value": [10, 8.04], "shape": {"cx": 416, "cy": 105.8, "r": 6}}
    And the chart describes "items.10.shape.r" as 7

  Scenario: The pointer on a point tells its values
    When the pointer rests on item 0 of series 0
    Then the tooltip reads:
      """
      A
      10, 8.04
      """

  Scenario: Zooming in keeps only the points inside
    Given a chart of:
      """qml
      ValueAxis {
          id: xAxis0
      }
      ValueAxis {}
      DataZoom {
          kind: "inside"
          startValue: 0
          endValue: 5
          filterMode: "filter"
          axis: xAxis0
      }
      ScatterSeries {
          xValues: [1, 4, 6, 9]
          values: [1, 2, 3, 4]
      }
      """
    And 1 second passes
    Then the chart shows 2 items
