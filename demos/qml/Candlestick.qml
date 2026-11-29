// ECharts example candlestick-simple: open, close, lowest, highest.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    CategoryAxis {
        categories: ["2017-10-24", "2017-10-25", "2017-10-26", "2017-10-27"]
    }
    ValueAxis {}
    CandlestickSeries {
        open: [20, 40, 31, 38]
        close: [34, 35, 38, 15]
        low: [10, 30, 33, 5]
        high: [38, 50, 44, 42]
    }
}
