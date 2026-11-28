# Sources:
#   https://echarts.apache.org/en/option.html#series-boxplot
#   https://echarts.apache.org/en/option.html#series-boxplot.data

Feature: A boxplot shows a sample's spread
  Each item is [min, Q1, median, Q3, max]: a box from Q1 to Q3 split at the median, whiskers
  out to min and max.

  Background:
    Given the demo "Boxplot" in the light palette
    And 1 second passes

  Scenario: One box per category
    Then the chart shows 5 items

  Scenario: The tooltip tells the five numbers
    When the pointer rests on item 2 of series 0
    Then the tooltip reads:
      """
      boxplot
      C min: 780, Q1: 840, median: 855, Q3: 880, max: 940
      """
