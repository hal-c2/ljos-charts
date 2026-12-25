# Sources:
#   https://echarts.apache.org/en/option.html#visualMap-continuous
#   https://echarts.apache.org/en/option.html#visualMap-continuous.calculable
#   https://echarts.apache.org/en/option.html#visualMap-piecewise
#   https://echarts.apache.org/en/api.html#events.datarangeselected

Feature: A colour map's handles and pieces choose the values shown
  A continuous visualMap with calculable handles shows the values between them; what is outside
  is not drawn and its part of the bar takes the inactive colour. A piecewise visualMap lists its
  pieces, which a click switches on and off. Either tells what was chosen in rangeSelected.

  Rule: The handles of a continuous map narrow its range
    # The Heatmap demo's map is a horizontal bar 140 pixels long from 0 to 10.

    Background:
      Given the demo "Heatmap" in the light palette
      And 1 second passes

    Scenario: The range is the whole map until a handle moves
      Then the chart describes "visualMaps.0.range" as [0, 10]
      And the chart shows 36 items

    Scenario: A handle dragged along the bar moves its end of the range
      When the colour map's low handle is dragged by 28, 0 pixels
      Then the chart describes "visualMaps.0.range" as [2, 10]
      And the chart shows 23 items
      And the last event is "rangeSelected"
      And the last event has "path" "2/10"

    Scenario: A handle pushes the other rather than cross it
      When the colour map's low handle is dragged by 200, 0 pixels
      Then the chart describes "visualMaps.0.range" as [10, 10]

    Scenario: The range between the handles moves whole
      Given the colour map's high handle is dragged by -70, 0 pixels
      When the colour map's range is dragged by 28, 0 pixels
      Then the chart describes "visualMaps.0.range" as [2, 7]

  Rule: A click on a piece switches it
    # The ColorSteps demo splits 0 to 10 into five pieces of 2.

    Background:
      Given the demo "ColorSteps" in the light palette
      And 1 second passes

    Scenario: The pieces are written from their bounds, and all are on
      Then the chart describes "visualMaps.0.pieces.0" as {"index": 0, "text": "0 - 2", "selected": true}
      And the chart describes "visualMaps.0.pieces.4.text" as "8 - 10"
      And the chart shows 36 items

    Scenario: A piece clicked is switched off, and its cells are not drawn
      When the colour map's piece 0 is clicked
      Then the chart describes "visualMaps.0.pieces.0.selected" as false
      And the chart shows 19 items
      And the last event is "rangeSelected"
      And the last event has "path" "1/2/3/4"

    Scenario: A piece clicked again is on again
      Given the colour map's piece 0 is clicked
      When the colour map's piece 0 is clicked
      Then the chart shows 36 items

  Rule: A map colours by the dimension it names
    # https://echarts.apache.org/en/option.html#visualMap-continuous.dimension
    # Without one it takes the last, the cell's value.

    Scenario: The cells take the colour of their column
      Given a chart of:
        """qml
        CategoryAxis {
            categories: ["A", "B"]
        }
        CategoryAxis {
            dimension: "y"
            categories: ["m", "n"]
        }
        ColorScale {
            min: 0
            max: 1
            dimension: 0
            colors: ["#000000", "#ffffff"]
        }
        HeatmapSeries {
            items: [[0, 0, 5], [1, 1, 5]]
        }
        """
      And 1 second passes
      Then the chart describes "items.0.color" as "rgba(0,0,0,1)"
      And the chart describes "items.1.color" as "rgba(255,255,255,1)"
