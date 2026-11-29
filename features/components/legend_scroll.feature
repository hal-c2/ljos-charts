# Sources:
#   https://echarts.apache.org/en/option.html#legend.type
#   https://echarts.apache.org/en/option.html#legend.scrollDataIndex
#   https://echarts.apache.org/en/option.html#legend.pageFormatter
#   https://echarts.apache.org/en/api.html#events.legendscroll
#   https://echarts.apache.org/en/api.html#action.legend.legendScroll

Feature: A scroll legend pages through names that do not fit
  A legend of kind "scroll" keeps its names on one line. What fits its width is one page; arrows
  at its end turn the pages, and the page it is on shows between them as "current/total". The app
  is told the first name of the page each time, and can set it.

  # Each page holds one name: a name takes about 70 pixels of the legend's 160, and the arrows
  # and the page text about 60.
  Background:
    Given a chart of:
      """qml
      Legend {
          kind: "scroll"
          width: 160
          top: "0"
      }
      CategoryAxis {
          categories: ["A", "B"]
      }
      ValueAxis {}
      BarSeries { name: "Alpha"; values: [1, 2] }
      BarSeries { name: "Bravo"; values: [2, 3] }
      BarSeries { name: "Charlie"; values: [3, 4] }
      BarSeries { name: "Delta"; values: [4, 5] }
      BarSeries { name: "Echo"; values: [5, 6] }
      """
    And 1 second passes

  Scenario: The first page shows, and says which of how many it is
    Then the chart describes "legendPages" as {"current": 1, "total": 5, "text": "1/5"}
    And the chart describes "legend.0" as {"name": "Alpha", "shown": true}
    And the chart describes "legend.1" as {"name": "Bravo", "shown": false}

  Scenario: The next arrow turns to the next page
    When the legend's next page arrow is clicked
    And 1 second passes
    Then the chart describes "legendPages.current" as 2
    And the chart describes "legend.0.shown" as false
    And the chart describes "legend.1.shown" as true
    And the last event is "legendScrolled"
    And the last event has "index" 1

  Scenario: The previous arrow on the first page does nothing
    When the legend's previous page arrow is clicked
    And 1 second passes
    Then the chart describes "legendPages.current" as 1
    And no event is told

  Scenario: The next arrow on the last page does nothing
    When the method "scrollLegend" of the chart is called with 4
    And 1 second passes
    And the legend's next page arrow is clicked
    And 1 second passes
    Then the chart describes "legendPages.current" as 5

  Scenario: The app can turn to the page of a name
    When the method "scrollLegend" of the chart is called with 2
    And 1 second passes
    Then the chart describes "legendPages.current" as 3
    And the chart describes "legend.2.shown" as true

  Scenario: A name on a page not shown is still switched by the app
    When the method "toggleLegend" of the chart is called with "Echo"
    And 1 second passes
    Then the chart describes "legend.4" as {"selected": false, "shown": false}
    And the chart shows 0 items of series 4
