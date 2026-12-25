# Sources:
#   https://echarts.apache.org/en/option.html#aria
#   https://echarts.apache.org/handbook/en/best-practices/aria/
#   https://www.w3.org/TR/wai-aria-1.2/#img

Feature: A screen reader is told what a chart shows
  A chart is a graphic named by its title. Its description says what its series are and gives their
  first values, in the words of ECharts' `aria`, until the app gives a description of its own.

  Scenario: A chart is told by its title, its series and their values
    Given a chart of:
      """qml
      Title {
          text: "Rain"
      }
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      BarSeries {
          name: "Oslo"
          values: [5, 1.5]
      }
      """
    And 1 second passes
    Then a screen reader is told of a graphic "Rain" that is:
      """
      This is a chart about "Rain" with type Bar chart named Oslo.
      The data is as follows: the data for Mon is 5, the data for Tue is 1.5.
      """

  Scenario: A chart without a title is still told of
    Given a chart of:
      """qml
      PieSeries {
          names: ["Rent", "Food"]
          values: [60, 40]
      }
      """
    And 1 second passes
    Then a screen reader is told of a graphic "Chart" that is:
      """
      This is a chart with type Pie chart.
      The data is as follows: the data for Rent is 60, the data for Food is 40.
      """

  Scenario: The description follows the values
    Given a chart of:
      """qml
      property var sold: [3, 5]
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      LineSeries {
          values: sold
      }
      """
    And 1 second passes
    When the demo's "sold" becomes [3, 8]
    And 1 second passes
    Then a screen reader is told of a graphic "Chart" that is:
      """
      This is a chart with type Line chart.
      The data is as follows: the data for Mon is 3, the data for Tue is 8.
      """

  Scenario: A series the legend switched off is not told of
    Given a chart of:
      """qml
      Legend {}
      CategoryAxis {
          categories: ["Mon"]
      }
      ValueAxis {}
      BarSeries {
          name: "Shop"
          values: [3]
      }
      BarSeries {
          name: "Online"
          values: [4]
      }
      """
    And 1 second passes
    When the legend item "Shop" is clicked
    And 1 second passes
    Then a screen reader is told of a graphic "Chart" that is:
      """
      This is a chart with type Bar chart named Online.
      The data is as follows: the data for Mon is 4.
      """

  Scenario: A series named by its dataset is told by that name, and not once switched off
    Given a chart of:
      """qml
      Legend {}
      CategoryAxis {}
      ValueAxis {}
      Dataset {
          id: sales
          rows: [["product", "2015", "2016"], ["Tea", 3, 4], ["Milk", 5, 6]]
      }
      BarSeries {
          dataset: sales
      }
      BarSeries {
          dataset: sales
      }
      """
    And 1 second passes
    When the legend item "2016" is clicked
    And 1 second passes
    Then a screen reader is told of a graphic "Chart" that is:
      """
      This is a chart with type Bar chart named 2015.
      The data is as follows: the data for Tea is 3, the data for Milk is 5.
      """

  Scenario: Values that never come to rest are told of all the same
    Given a chart of:
      """qml
      property var sold: [3, 5]
      CategoryAxis {
          categories: ["Mon", "Tue"]
      }
      ValueAxis {}
      LineSeries {
          values: sold
      }
      """
    And 1 second passes
    When the demo's "sold" becomes [3, 6]
    And 100 milliseconds pass
    And the demo's "sold" becomes [3, 7]
    And 100 milliseconds pass
    And the demo's "sold" becomes [3, 8]
    And 100 milliseconds pass
    Then a screen reader is told of a graphic "Chart" that is:
      """
      This is a chart with type Line chart.
      The data is as follows: the data for Mon is 3, the data for Tue is 8.
      """

  Scenario: The app's own name and description take the place of the chart's
    Given the demo "Described"
    And 1 second passes
    Then a screen reader is told of a graphic "Sales this week" that is:
      """
      Sales rose from 3 on Monday to 9 on Wednesday.
      """

  Scenario: The Tab key takes the focus to the chart
    Given the demo "Line"
    And 1 second passes
    When the Tab key is pressed
    Then a screen reader is told that the chart has the focus
