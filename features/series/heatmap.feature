# Sources:
#   https://echarts.apache.org/en/option.html#series-heatmap
#   https://echarts.apache.org/en/option.html#visualMap-continuous

Feature: A heatmap colours each cell by its value
  On a grid of two category axes each item [x, y, value] fills its cell. A continuous visualMap
  maps the value to a colour between its ends: with no colours of its own, from a pale tint of
  the palette's first colour up to that colour.

  Background:
    Given the demo "Heatmap" in the light palette
    And 1 second passes

  Scenario: One cell per item
    Then the chart shows 36 items

  Scenario: The tooltip tells the cell's value
    When the pointer rests on item 20 of series 0
    Then the tooltip reads:
      """
      Punch Card
      4p, Friday 10
      """

  Scenario: The highest value takes the visualMap's top colour, the lowest its bottom one
    Then the chart describes "items.20.color" as "rgba(80,112,221,1)"
    And the chart describes "items.2.color" as "rgba(211,219,247,1)"
