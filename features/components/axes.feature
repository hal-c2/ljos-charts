# Sources:
#   https://echarts.apache.org/en/option.html#xAxis
#   https://echarts.apache.org/en/option.html#yAxis.min
#   https://echarts.apache.org/en/option.html#yAxis.scale
#   https://echarts.apache.org/en/option.html#yAxis.splitNumber
#   https://echarts.apache.org/en/option.html#yAxis.position
#   https://echarts.apache.org/en/option.html#xAxis.axisLabel.interval
#   https://echarts.apache.org/en/option.html#xAxis.axisLabel.rotate
#   https://echarts.apache.org/en/option.html#xAxis.axisLabel.fontSize

Feature: Axes span the data with round ticks
  A value axis reaches from zero, or from near the data with `scale`, to a round number past the
  data, in about five steps of 1, 2, 3 or 5 times a power of ten. A category axis has one tick per
  category. An end the option fixes stays where it is put. An axis over data that streams keeps its
  extent and ticks while the data moves inside them.

  Scenario Outline: A value axis takes round steps past its data
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B", "C"]
      }
      ValueAxis {}
      BarSeries {
          values: [<low>, <mid>, <high>]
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
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B", "C"]
      }
      ValueAxis {
          scale: true
      }
      LineSeries {
          values: [1020, 1046, 1033]
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [1020, 1025, 1030, 1035, 1040, 1045, 1050]

  Scenario: A fixed end stays where the option puts it
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {
          max: 95
      }
      BarSeries {
          values: [40, 93]
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [0, 20, 40, 60, 80, 95]

  Scenario: A category axis has a tick for each category
    Given the demo "Axes"
    And 1 second passes
    Then the chart describes "axes.0" as {"axis": "x0", "type": "category", "ticks": ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]}

  Scenario Outline: A category axis's label interval skips that many categories between labels
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
          labelInterval: <interval>
      }
      ValueAxis {}
      BarSeries {
          values: [3, 9, 4, 12, 7, 5, 10]
      }
      """
    And 1 second passes
    Then the labels of axis "x0" read <labels>
    And the chart describes "axes.0.ticks" as ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]

    Examples:
      | interval | labels                                              |
      | 0        | ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]   |
      | 1        | ["Mon", "Wed", "Fri", "Sun"]                        |
      | 2        | ["Mon", "Thu", "Sun"]                               |

  @native-only
  Scenario: A category axis's labels turn by labelRotate and stay inside a grid that contains them
    The web draws a turned label upright (docs/DESIGN.md §8.1), so this is the desktop's.
    Given a chart of:
      """qml
      PlotArea {
          left: "8"
          top: "16"
          right: "24"
          bottom: "8"
          containLabel: true
      }
      CategoryAxis {
          categories: ["Category number 1", "Category number 2", "Category number 3", "Category number 4", "Category number 5", "Category number 6"]
          labelRotate: 45
          labelInterval: 0
      }
      ValueAxis {}
      BarSeries {
          values: [3, 9, 4, 12, 7, 5]
      }
      """
    And 1 second passes
    Then the labels of axis "x0" read ["Category number 1", "Category number 2", "Category number 3", "Category number 4", "Category number 5", "Category number 6"]
    And the chart describes "axes.0.labels.0.rotate" as 45
    And every label of axis "x0" lies between y 16 and 392
    And every label of axis "x0" lies between x 8 and 616

  Scenario: A grid that contains turned labels holds them as the backend draws them
    The desktop draws them turned. The web cannot turn a page's text, so the chart lays them out upright there and makes room for them upright (docs/DESIGN.md §8.1).
    Given a chart of:
      """qml
      PlotArea {
          left: "8"
          top: "16"
          right: "24"
          bottom: "8"
          containLabel: true
      }
      CategoryAxis {
          categories: ["Category number 1", "Category number 2", "Category number 3", "Category number 4", "Category number 5", "Category number 6"]
          labelRotate: 45
          labelInterval: 0
      }
      ValueAxis {}
      BarSeries {
          values: [3, 9, 4, 12, 7, 5]
      }
      """
    And 1 second passes
    Then the labels of axis "x0" read ["Category number 1", "Category number 2", "Category number 3", "Category number 4", "Category number 5", "Category number 6"]
    And every label of axis "x0" lies between y 16 and 392
    And every label of axis "x0" lies between x 8 and 616

  Scenario: Two value axes each span their own series
    Given the demo "Axes"
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [0, 10, 20, 30, 40, 50, 60, 70, 80]
    And the chart describes "axes.2.ticks" as [0, 2, 4, 6, 8, 10, 12]

  Scenario: An axis over a ChartData keeps its ticks while the data moves inside them
    Given a chart of:
      """qml
      property int moved: 0
      Component.onCompleted: points.setColumns({ x: [1, 2, 3], y: [-88, 10, 115] })
      onMovedChanged: points.setColumns({ x: [1, 2, 3], y: moved === 1 ? [-97, 5, 98] : [-90, 0, 190] })
      ValueAxis {
          scale: true
      }
      ValueAxis {
          scale: true
      }
      ChartData { id: points }
      ScatterSeries {
          source: points
          xRole: "x"
          valueRole: "y"
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [-100, -50, 0, 50, 100, 150]
    When the demo's "moved" becomes 1
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [-100, -50, 0, 50, 100, 150]
    When the demo's "moved" becomes 2
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [-100, -50, 0, 50, 100, 150, 200]

  Scenario: An axis that is not stable fits every change, as ECharts does
    Given a chart of:
      """qml
      property int moved: 0
      Component.onCompleted: points.setColumns({ x: [1, 2, 3], y: [-88, 10, 115] })
      onMovedChanged: points.setColumns({ x: [1, 2, 3], y: [-97, 5, 98] })
      ValueAxis {
          scale: true
      }
      ValueAxis {
          scale: true
          stable: false
      }
      ChartData { id: points }
      ScatterSeries {
          source: points
          xRole: "x"
          valueRole: "y"
      }
      """
    And 1 second passes
    When the demo's "moved" becomes 1
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [-120, -90, -60, -30, 0, 30, 60, 90, 120]

  Scenario: An axis over values a series writes fits every change
    Given a chart of:
      """qml
      property int moved: 0
      CategoryAxis {
          categories: ["A", "B", "C"]
      }
      ValueAxis {
          scale: true
      }
      LineSeries {
          values: moved === 1 ? [-97, 5, 98] : [-88, 10, 115]
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [-100, -50, 0, 50, 100, 150]
    When the demo's "moved" becomes 1
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [-120, -90, -60, -30, 0, 30, 60, 90, 120]

  Scenario: An axis's labelSize overrides the chart's text size on that axis alone
    Given a chart of:
      """qml
      fontSize: 18
      CategoryAxis {
          categories: ["A", "B"]
          labelSize: 10
      }
      ValueAxis {}
      BarSeries {
          values: [1, 2]
      }
      """
    And 1 second passes
    Then the chart describes "axes.0.labels.0.size" as 10
    And the chart describes "axes.1.labels.0.size" as 18
