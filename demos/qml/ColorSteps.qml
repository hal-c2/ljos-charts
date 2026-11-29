// The heatmap of the Heatmap demo, coloured in five steps by a piecewise
// visualMap at the right, whose pieces a click switches on and off.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    PlotArea {
        left: "80"
        top: "20"
        right: "120"
        bottom: "40"
    }
    CategoryAxis {
        splitAreas: true
        categories: ["12a", "2a", "4a", "6a", "8a", "10a", "12p", "2p", "4p", "6p", "8p", "10p"]
    }
    CategoryAxis {
        splitAreas: true
        categories: ["Saturday", "Friday", "Thursday"]
    }
    ColorSteps {
        min: 0
        max: 10
        splitNumber: 5
        colors: ["#e0f3f8", "#abd9e9", "#74add1", "#4575b4", "#313695"]
        right: "10"
        top: "center"
    }
    HeatmapSeries {
        name: "Punch Card"
        labelVisible: true
        xValues: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]
        yValues: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]
        values: [5, 1, 0, 0, 0, 2, 3, 7, 6, 4, 2, 1, 7, 0, 0, 1, 3, 4, 6, 9, 10, 8, 5, 2, 1, 1, 0, 0, 2, 5, 8, 6, 4, 3, 3, 0]
    }
}
