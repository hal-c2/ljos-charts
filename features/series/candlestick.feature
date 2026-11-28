# Sources:
#   https://echarts.apache.org/en/option.html#series-candlestick
#   https://echarts.apache.org/en/option.html#series-candlestick.data

Feature: A candlestick shows a day's open, close, lowest and highest
  Each item is [open, close, lowest, highest]. A body runs from open to close, a wick from
  lowest to highest; a day that closes higher is red and one that closes lower is green, as
  ECharts colours them.

  Background:
    Given the demo "Candlestick" in the light palette
    And 1 second passes

  Scenario: One candle per day
    Then the chart shows 4 items

  Scenario: The tooltip tells all four values
    When the pointer rests on item 1 of series 0
    Then the tooltip reads:
      """
      2017-10-25 open: 40, close: 35, lowest: 30, highest: 50
      """

  Scenario: A rising day and a falling day take different colours
    Then the chart describes "items.0.color" as "rgba(235,84,84,1)"
    And the chart describes "items.1.color" as "rgba(71,178,98,1)"
