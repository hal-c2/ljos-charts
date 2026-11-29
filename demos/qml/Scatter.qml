// ECharts example scatter-simple: two value axes, symbols sized by value.
import Ljos.Charts

Demo {
    Legend {}
    Tooltip {}
    ValueAxis {
        scale: true
    }
    ValueAxis {
        scale: true
    }
    ScatterSeries {
        name: "A"
        symbolSize: 12
        xValues: [10, 8.07, 13, 9.05, 11, 14, 13.4, 10, 14, 12.5]
        values: [8.04, 6.95, 7.58, 8.81, 8.33, 7.66, 6.81, 6.33, 8.96, 6.82]
    }
    ScatterSeries {
        name: "B"
        symbol: "diamond"
        symbolSize: 14
        xValues: [9.15, 11.5, 3.03, 12.2, 2.02, 1.05, 4.05, 6.03, 12, 12, 7.08, 5.02]
        values: [7.2, 7.2, 4.23, 7.83, 4.47, 3.33, 4.96, 7.24, 6.26, 8.84, 5.82, 5.68]
    }
}
