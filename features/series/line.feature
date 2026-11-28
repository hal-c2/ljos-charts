# Sources:
#   https://echarts.apache.org/en/option.html#series-line
#   https://echarts.apache.org/en/option.html#series-line.smooth
#   https://echarts.apache.org/en/option.html#series-line.step
#   https://echarts.apache.org/en/option.html#xAxis.boundaryGap

Feature: A line joins its points across the categories
  Each point sits in the middle of its category's band at the height of its value; the line
  joins them straight, smoothly, or in steps. A point is something the pointer can rest on.

  Background:
    Given the demo "Line" in the light palette
    And 1 second passes

  Scenario: Each point sits in its band at its value
    Then the chart shows 7 items of series 0
    And the chart describes "items.0.shape" as {"cx": 130.3, "cy": 180.6}
    And the chart describes "items.6.shape" as {"cx": 541.7, "cy": 95.6}

  Scenario: The pointer on a point tells of its category
    When the pointer rests on item 4 of series 0
    Then the tooltip reads:
      """
      Fri
      Visits 1,290
      Sign-ups 590
      """

  Scenario: Points move to new values
    When the option is merged with:
      """json
      { "series": [{ "data": [1500, 932, 901, 934, 1290, 1330, 1320] }] }
      """
    And 600 milliseconds pass
    Then the chart describes "items.0.shape.cy" as 65

  Scenario: With boundaryGap false the first point is on the axis
    Given a chart with the option:
      """json
      {
        "xAxis": { "type": "category", "boundaryGap": false, "data": ["A", "B", "C"] },
        "yAxis": {},
        "series": [{ "type": "line", "data": [1, 2, 3] }]
      }
      """
    And 1 second passes
    Then the chart describes "items.0.shape.cx" as 96
    And the chart describes "items.2.shape.cx" as 576
