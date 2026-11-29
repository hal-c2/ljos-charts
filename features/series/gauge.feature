# Sources:
#   https://echarts.apache.org/en/option.html#series-gauge

Feature: A gauge points at its value on an arc
  The arc runs from 225° to -45°, the value's place on it as far as the value is from min to
  max. A progress arc fills up to it and the detail tells it.

  Background:
    Given the demo "Gauge" in the light palette
    And 1 second passes

  Scenario: One pointer per item
    Then the chart shows 1 item

  Scenario: The tooltip follows its formatter
    When the pointer rests on item 0 of series 0
    Then the tooltip reads:
      """
      Pressure <br/>SCORE : 50%
      """

  Scenario: A value takes the palette's colour
    The arc's colour at the value's place is only for `"auto"`: on the palette's own arc the
    pointer would vanish into it.
    Then the chart describes "items.0.color" as "rgba(80,112,221,1)"
