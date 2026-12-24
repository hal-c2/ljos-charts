# Sources:
#   https://echarts.apache.org/en/option.html#radar
#   https://echarts.apache.org/en/option.html#series-radar

Feature: A radar draws each item as a polygon over its indicators
  The indicators are spokes, clockwise from the top; each value sits along its spoke as far as
  it is from the indicator's min to its max.

  Background:
    Given the demo "Radar" in the light palette
    And 1 second passes

  Scenario: Each item puts one point on each spoke
    Then the chart shows 12 items

  Scenario: The legend names the items, and hiding one hides its polygon
    Then the chart describes "legend" as [{"name": "Allocated Budget", "selected": true}, {"name": "Actual Spending", "selected": true}]
    When the legend item "Actual Spending" is clicked
    And 1 second passes
    Then the chart shows 6 items

  Scenario: The pointer on a point tells the item
    When the pointer rests on item 0 of series 0
    Then the tooltip reads:
      """
      Budget vs spending
      Allocated Budget Sales: 4,200, Administration: 3,000, Information Technology: 20,000, Customer Support: 35,000, Development: 50,000, Marketing: 18,000
      """

  Scenario: A series is drawn on the axes it names
    # https://echarts.apache.org/en/option.html#series-radar.radarIndex
    Given a chart of:
      """qml
      RadarAxes {
          center: ["25%", "50%"]
          indicators: [{ name: "a", max: 9 }, { name: "b", max: 9 }, { name: "c", max: 9 }]
      }
      RadarAxes {
          id: right
          center: ["75%", "50%"]
          indicators: [{ name: "a", max: 9 }, { name: "b", max: 9 }, { name: "c", max: 9 }]
      }
      RadarSeries {
          radarAxes: right
          rows: [{ name: "One", value: [3, 6, 9] }]
      }
      """
    And 1 second passes
    Then the chart describes "items.0.shape.cx" as 480
