# Sources:
#   https://echarts.apache.org/en/option.html#series-line
#   https://echarts.apache.org/en/option.html#series-line.smooth
#   https://echarts.apache.org/en/option.html#series-line.smoothMonotone
#   https://echarts.apache.org/en/option.html#series-line.step
#   https://echarts.apache.org/en/option.html#xAxis.boundaryGap

Feature: A line joins its points across the categories
  Each point sits in the middle of its category's band at the height of its value; the line
  joins them straight, smoothly, or in steps. A smooth line bends between its points and never past
  them: it stays between the values it joins. A point is something the pointer can rest on.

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
    When the demo's "visits.values" becomes [1500, 932, 901, 934, 1290, 1330, 1320]
    And 600 milliseconds pass
    Then the chart describes "items.0.shape.cy" as 65

  Scenario: With boundaryGap false the first point is on the axis
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B", "C"]
          boundaryGap: false
      }
      ValueAxis {}
      LineSeries {
          values: [1, 2, 3]
      }
      """
    And 1 second passes
    Then the chart describes "items.0.shape.cx" as 96
    And the chart describes "items.2.shape.cx" as 576

  Scenario: A null among the values is a gap, not a zero
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B", "C", "D"]
      }
      ValueAxis {
          scale: true
      }
      LineSeries {
          values: [30, null, 40, 35]
      }
      """
    And 1 second passes
    Then the chart shows 3 items of series 0
    And the chart describes "items.1" as {"name": "C", "value": 40}
    And the labels of axis "y0" read ["30", "32", "34", "36", "38", "40"]

  Scenario Outline: A smooth line stays between the values it joins
    The chart describes the box its line is drawn in: 0 stands at 320 and 10 at 65.

    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["Mon", "Tue", "Wed", "Thu", "Fri"]
      }
      ValueAxis {
          min: 0
      }
      LineSeries {
          smooth: <smooth>
          values: [0, 0, 10, 0, 0]
      }
      """
    And 1 second passes
    Then the chart describes "lines.0" as {"seriesIndex": 0, "x": 144, "y": 65, "width": 384, "height": 255}

    Examples:
      | smooth |
      | true   |
      | 0.3    |
      | 1      |

  Scenario: A smooth area stands on the axis
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["Mon", "Tue", "Wed", "Thu", "Fri"]
      }
      ValueAxis {
          min: 0
      }
      AreaSeries {
          smooth: true
          smoothMonotone: "x"
          values: [0, 0, 10, 0, 0]
      }
      """
    And 1 second passes
    Then the chart describes "lines.0" as {"x": 144, "y": 65, "width": 384, "height": 255}
