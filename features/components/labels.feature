# Sources:
#   https://echarts.apache.org/en/option.html#series-line.label
#   https://echarts.apache.org/en/option.html#series-scatter.label
#   https://echarts.apache.org/en/option.html#series-heatmap.label

Feature: A label says what its series tells it to
  Every series on two axes labels its items by the same properties: whether, what, where and how
  far turned.

  Scenario Outline: A label is its item's value unless it has a template
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      <type> {
          name: "Sold"
          values: [1200, 2400]
          <label>
      }
      """
    And 1 second passes
    Then the chart describes "items.1.label" as {"text": "<text>"}

    Examples:
      | type          | label                                             | text        |
      | LineSeries    | labelVisible: true                                | 2,400       |
      | AreaSeries    | labelVisible: true; labelFormatter: "{b}: {c}"    | Tue: 2,400  |
      | BarSeries     | labelVisible: true; labelFormatter: "{b}: {c}"    | Tue: 2,400  |
      | ScatterSeries | labelVisible: true                                | 2,400       |
      | ScatterSeries | labelVisible: true; labelFormatter: "{a} on {b}"  | Sold on Tue |

  Scenario: A label stands where it is told to
    # Over a line's point unless it is told.
    Given a chart of:
      """qml
      property string side: "top"
      CategoryAxis {
          categories: ["Mon"]
      }
      ValueAxis {
          min: 0
          max: 10
      }
      ScatterSeries {
          values: [5]
          symbolSize: 20
          labelVisible: true
          labelPosition: side
      }
      """
    And 1 second passes
    Then the chart describes "items.0.label" as {"align": "center", "baseline": "bottom"}
    When the demo's "side" becomes "right"
    And 1 second passes
    Then the chart describes "items.0.label" as {"align": "left", "baseline": "middle"}
