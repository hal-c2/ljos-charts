# Sources:
#   https://echarts.apache.org/en/option.html#xAxis
#   https://echarts.apache.org/en/option.html#yAxis.min
#   https://echarts.apache.org/en/option.html#yAxis.scale
#   https://echarts.apache.org/en/option.html#yAxis.splitNumber
#   https://echarts.apache.org/en/option.html#yAxis.position

Feature: Axes span the data with round ticks
  A value axis reaches from zero, or from near the data with `scale`, to a round number past the
  data, in about five steps of 1, 2, 3 or 5 times a power of ten. A category axis has one tick per
  category. An end the option fixes stays where it is put.

  Scenario Outline: A value axis takes round steps past its data
    Given a chart with the option:
      """json
      {
        "xAxis": { "type": "category", "data": ["A", "B", "C"] },
        "yAxis": { "type": "value" },
        "series": [{ "type": "bar", "data": [<low>, <mid>, <high>] }]
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks" as <ticks>

    Examples:
      | low | mid  | high | ticks                                    |
      | 5   | 20   | 36   | [0, 10, 20, 30, 40]                      |
      | 820 | 1330 | 932  | [0, 300, 600, 900, 1200, 1500]           |
      | 82  | 310  | 120  | [0, 50, 100, 150, 200, 250, 300, 350]    |
      | -3  | 4    | 1    | [-3, -2, -1, 0, 1, 2, 3, 4]              |
      | 0.2 | 0.7  | 0.45 | [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7]      |

  Scenario: With scale the axis need not reach zero
    Given a chart with the option:
      """json
      {
        "xAxis": { "type": "category", "data": ["A", "B", "C"] },
        "yAxis": { "type": "value", "scale": true },
        "series": [{ "type": "line", "data": [1020, 1046, 1033] }]
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [1020, 1025, 1030, 1035, 1040, 1045, 1050]

  Scenario: A fixed end stays where the option puts it
    Given a chart with the option:
      """json
      {
        "xAxis": { "type": "category", "data": ["A", "B"] },
        "yAxis": { "type": "value", "max": 95 },
        "series": [{ "type": "bar", "data": [40, 93] }]
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [0, 20, 40, 60, 80, 95]

  Scenario: A category axis has a tick for each category
    Given the demo "Axes"
    And 1 second passes
    Then the chart describes "axes.0" as {"axis": "x0", "type": "category", "ticks": ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]}

  Scenario: Two value axes each span their own series
    Given the demo "Axes"
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [0, 10, 20, 30, 40, 50, 60, 70, 80]
    And the chart describes "axes.2.ticks" as [0, 2, 4, 6, 8, 10, 12]
