# Sources:
#   https://echarts.apache.org/en/option.html#xAxis
#   https://echarts.apache.org/en/option.html#yAxis.min
#   https://echarts.apache.org/en/option.html#yAxis.scale
#   https://echarts.apache.org/en/option.html#yAxis.splitNumber
#   https://echarts.apache.org/en/option.html#yAxis.position
#   https://echarts.apache.org/en/option.html#xAxis.axisLabel.interval
#   https://echarts.apache.org/en/option.html#xAxis.axisLabel.rotate
#   https://echarts.apache.org/en/option.html#xAxis.axisLabel.fontSize
#   https://echarts.apache.org/en/option.html#xAxis.axisLabel.formatter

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

  Scenario: A function writes each label from its value, or its category's name and place
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["North", "South"]
          labelFormatter: (name, index) => (index + 1) + ". " + name
      }
      ValueAxis {
          labelFormatter: value => "$" + value / 1000 + "K"
      }
      BarSeries {
          values: [1000, 4000]
      }
      """
    And 1 second passes
    Then the labels of axis "x0" read ["1. North", "2. South"]
    And the labels of axis "y0" read ["$0K", "$1K", "$2K", "$3K", "$4K"]

  Scenario: The labels follow a property their function reads for one of them
    Given a chart of:
      """qml
      property string middle: "half"
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {
          labelFormatter: value => value === 20 ? middle : value + " %"
      }
      BarSeries {
          values: [10, 40]
      }
      """
    And 1 second passes
    Then the labels of axis "y0" read ["0 %", "10 %", "half", "30 %", "40 %"]
    When the demo's "middle" becomes "even"
    Then the labels of axis "y0" read ["0 %", "10 %", "even", "30 %", "40 %"]
    When the pointer rests on item 1 of series 0
    And the pointer leaves the chart
    And the demo's "middle" becomes "half again"
    Then the labels of axis "y0" read ["0 %", "10 %", "half again", "30 %", "40 %"]

  Scenario Outline: A label whose function makes no text is written as without one
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {
          labelFormatter: value => <made>
      }
      BarSeries {
          values: [10, 40]
      }
      """
    And 1 second passes
    Then the labels of axis "y0" read ["0", "10", "20", "30", "40"]
    And the log has 1 warning with "labelFormatter <said>"

    Examples:
      | made                             | said               |
      | { throw new Error("no unit"); }  | threw              |
      | undefined                        | returned undefined |
      | ({ text: value })                | returned an object |

  Scenario: A still chart calls none of its functions
    Given a chart of:
      """qml
      Tooltip {
          trigger: "axis"
          formatter: points => { console.warn("asked for the tooltip"); return points[0].name }
      }
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {
          labelFormatter: value => { console.warn("asked for a label"); return value + " kg" }
      }
      BarSeries {
          values: [10, 40]
      }
      """
    And 1 second passes
    And the pointer rests on item 1 of series 0
    And 1 second passes
    And what was logged so far is set aside
    When 5 seconds pass
    Then nothing is logged

  Scenario: Every label follows what the app does with the item under the pointer
    Given a chart of:
      """qml
      property int over: -1
      Tooltip {}
      CategoryAxis {
          categories: ["A", "B", "C", "D"]
          labelFormatter: (name, index) => {
              if (index !== over)
                  return name
              console.warn("marked " + name)
              return "[" + name + "]"
          }
      }
      ValueAxis {}
      BarSeries {
          values: [3, 5, 4, 6]
      }
      Connections {
          target: chart
          function onHovered(seriesIndex, dataIndex) {
              over = dataIndex
          }
      }
      """
    And 1 second passes
    When the pointer rests on item 1 of series 0
    Then the log has a warning with "marked B"
    And the labels of axis "x0" read ["A", "[B]", "C", "D"]
    When the pointer rests on item 2 of series 0
    Then the log has a warning with "marked C"
    And the labels of axis "x0" read ["A", "B", "[C]", "D"]

  Scenario: A chart in motion asks for the ends of an axis, and for every label once at rest
    Given a chart of:
      """qml
      property var sold: [10, 40]
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {
          max: 40
          labelFormatter: value => { console.warn("asked for a label"); return value + " kg" }
      }
      BarSeries {
          values: sold
      }
      """
    And 1 second passes
    And the demo's "sold" becomes [20, 30]
    And 100 milliseconds pass
    And what was logged so far is set aside
    When 16 milliseconds pass
    Then the log has 2 warnings with "asked for a label"

  Scenario: A binding that makes its function anew is warned of once
    Given a chart of:
      """qml
      property string unit: "kg"
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {
          labelFormatter: {
              const u = unit
              return value => { throw new Error("no word for " + u) }
          }
      }
      BarSeries {
          values: [10, 40]
      }
      """
    And 1 second passes
    When the demo's "unit" becomes "t"
    And 1 second passes
    And the demo's "unit" becomes "lb"
    And 1 second passes
    Then the log has 1 warning with "labelFormatter threw"

  Scenario Outline: A log axis starts and ends where the option puts it
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B", "C", "D"]
      }
      LogAxis {
          <option>
      }
      LineSeries {
          values: [3, 20, 300, 9000]
      }
      """
    And 1 second passes
    Then the labels of axis "y0" read <labels>

    Examples:
      | option             | labels                                  |
      | min: 2             | ["2", "10", "100", "1,000", "10,000"]   |
      | max: 2000          | ["1", "10", "100", "1,000", "2,000"]    |
      | min: 5; max: 20000 | ["5", "10", "100", "1,000", "10,000", "20,000"] |

  Scenario: An axis leaves its data the room it is told to
    Given a chart of:
      """qml
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {
          scale: true
          boundaryGap: ["10%", "20%"]
      }
      LineSeries {
          values: [20, 60]
      }
      """
    And 1 second passes
    Then the chart describes "axes.1.ticks" as [10, 20, 30, 40, 50, 60, 70]
