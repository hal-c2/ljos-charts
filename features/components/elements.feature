# Sources:
#   https://echarts.apache.org/en/option.html#series
#   https://doc.qt.io/qt-6/qml-qtqml-models-instantiator.html

Feature: A chart is the elements declared in it
  Series, axes and components are elements written inside the chart, in the order they are
  written. An Instantiator among them stands for the elements it makes, one per row of its
  model, so an app declares many series from a model and the chart follows the model.

  # The web facade has no Instantiator yet (docs/DESIGN.md section 8, gap 9).
  @native-only
  Scenario: An Instantiator's objects are the chart's series, in row order
    Given a chart of:
      """qml
      Legend {}
      ValueAxis {}
      ValueAxis {}
      Instantiator {
          model: 3
          LineSeries {
              name: "S" + index
              xValues: [0, 1]
              values: [index, index + 1]
          }
      }
      """
    And 1 second passes
    Then the chart describes "legend" as [{"name": "S0", "selected": true}, {"name": "S1", "selected": true}, {"name": "S2", "selected": true}]

  # The web facade has no Instantiator yet (docs/DESIGN.md section 8, gap 9).
  @native-only
  Scenario: A row added to the Instantiator's model adds a series
    Given a chart of:
      """qml
      property int lines: 2
      Legend {}
      ValueAxis {}
      ValueAxis {}
      Instantiator {
          model: lines
          LineSeries {
              name: "S" + index
              xValues: [0, 1]
              values: [index, index + 1]
          }
      }
      """
    And 1 second passes
    When the demo's "lines" becomes 3
    And 1 second passes
    Then the chart describes "legend" as [{"name": "S0", "selected": true}, {"name": "S1", "selected": true}, {"name": "S2", "selected": true}]
