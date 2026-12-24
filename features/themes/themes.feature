# Sources:
#   https://echarts.apache.org/en/api.html#echarts.init
#   https://echarts.apache.org/handbook/en/concepts/style/
#   https://echarts.apache.org/en/theme-builder.html
#   https://echarts.apache.org/en/option.html#textStyle.fontSize
#   docs/DESIGN.md §7 (light and dark from the app's palette)

Feature: A chart follows the app's palette, light or dark
  With no theme of its own a chart is light or dark as the app is. A theme can give the app's own
  colours: the series take them in turn and the chart's background is the app's.

  Scenario Outline: The series take the theme's colours in turn
    Given the demo "Themes" in the <palette> palette
    And 1 second passes
    Then the chart describes "items.0.color" as "<first>"
    And the chart describes "items.5.color" as "<second>"
    And the chart describes "background" as "<background>"

    Examples:
      | palette               | first               | second              | background          |
      | light                 | rgba(47,91,211,1)   | rgba(46,133,64,1)   | rgba(251,251,253,1) |
      | dark                  | rgba(122,162,247,1) | rgba(158,206,106,1) | rgba(26,27,38,1)    |

  Scenario: Without a theme the chart is light as the app is
    Given the demo "Bar" in the light palette
    And 1 second passes
    Then the chart describes "dark" as false
    And the chart describes "palette.0" as "rgba(80,112,221,1)"

  Scenario: Without a theme the chart is dark as the app is, on the app's own background
    Given the demo "Bar" in the dark palette
    And 1 second passes
    Then the chart describes "dark" as true
    And the chart describes "palette.0" as "rgba(80,112,221,1)"
    And the chart describes "background" as "rgba(0,0,0,0)"

  Scenario: An option's own colours win over the theme's
    Given a chart of:
      """qml
      palette: ["#123456"]
      CategoryAxis {
          categories: ["A"]
      }
      ValueAxis {}
      BarSeries {
          values: [1]
      }
      """
    And 1 second passes
    Then the chart describes "items.0.color" as "rgba(18,52,86,1)"

  Scenario: Every text is in the chart's font family
    Given a chart of:
      """qml
      fontFamily: "DejaVu Serif"
      CategoryAxis {
          categories: ["A"]
      }
      ValueAxis {}
      BarSeries {
          values: [1]
      }
      """
    And 1 second passes
    Then the chart describes "fontFamily" as "DejaVu Serif"

  Scenario: Every text follows the chart's font size
    An app whose text is larger sets it once. The text ECharts draws larger than the rest, a title
    or the readout, keeps its proportion to it.

    Given a chart of:
      """qml
      fontSize: 18
      CategoryAxis {
          categories: ["A"]
      }
      ValueAxis {}
      BarSeries {
          values: [1]
      }
      """
    And 1 second passes
    Then the chart describes "fontSize" as 18
    And the chart describes "axes.0.labels.0.size" as 18
    And the chart describes "axes.1.labels.0.size" as 18

  Scenario: Without a font size the text is ECharts' 12 pixels
    Given the demo "Bar" in the light palette
    And 1 second passes
    Then the chart describes "fontSize" as 12
    And the chart describes "axes.0.labels.0.size" as 12

  Scenario: Large text keeps its room beside the plot
    The margins ECharts leaves are for its 12 pixel text. A person who reads larger text still
    sees the title, the subtitle and the axis' labels whole.

    Given a chart of:
      """qml
      fontSize: 24
      Title {
          text: "Visitors"
          subtext: "By weekday"
      }
      CategoryAxis {
          categories: ["A"]
      }
      ValueAxis {}
      BarSeries {
          values: [1]
      }
      """
    And 1 second passes
    Then the chart describes "grids.0.y" as 95

  Scenario: A plot whose edges are set keeps them at any text size
    Given a chart of:
      """qml
      fontSize: 24
      Title {
          text: "Visitors"
          subtext: "By weekday"
      }
      PlotArea {
          top: "40"
      }
      CategoryAxis {
          categories: ["A"]
      }
      ValueAxis {}
      BarSeries {
          values: [1]
      }
      """
    And 1 second passes
    Then the chart describes "grids.0.y" as 40

  Scenario: A long category stays in the chart at any text size
    As ECharts 6 does it: a plot whose labels would leave the chart gives them the room, and one
    whose labels fit stays where it is.
    Given a chart of:
      """qml
      fontSize: 24
      CategoryAxis {
          dimension: "y"
          categories: ["Reykjanesbær", "Akureyri"]
      }
      ValueAxis {
          dimension: "x"
      }
      BarSeries {
          values: [1, 2]
      }
      """
    And 1 second passes
    Then the labels of axis "y0" read ["Reykjanesbær", "Akureyri"]
    And every label of axis "y0" lies between x 0 and 640
