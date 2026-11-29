// ECharts example heatmap-cartesian, cut to three days: each cell is
// [hour, day, value], coloured by a continuous visualMap.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    PlotArea {
        left: "60"
        top: "20"
        right: "30"
        bottom: "90"
    }
    CategoryAxis {
        splitAreas: true
        categories: ["12a", "2a", "4a", "6a", "8a", "10a", "12p", "2p", "4p", "6p", "8p", "10p"]
    }
    CategoryAxis {
        splitAreas: true
        categories: ["Saturday", "Friday", "Thursday"]
    }
    ColorScale {
        min: 0
        max: 10
        calculable: true
        orient: "horizontal"
        left: "center"
        bottom: "10"
    }
    HeatmapSeries {
        name: "Punch Card"
        labelVisible: true
        xValues: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]
        yValues: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]
        values: [5, 1, 0, 0, 0, 2, 3, 7, 6, 4, 2, 1, 7, 0, 0, 1, 3, 4, 6, 9, 10, 8, 5, 2, 1, 1, 0, 0, 2, 5, 8, 6, 4, 3, 3, 0]
    }
}
