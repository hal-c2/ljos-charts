// ECharts example parallel-simple: three rows over four axes, one of
// them of categories. A drag along an axis brushes it: the rows outside
// the interval fade, and a click on the axis clears it.
import Ljos.Charts

Demo {
    Tooltip {}
    ParallelAxis {
        name: "Price"
        column: 0
    }
    ParallelAxis {
        name: "Net Weight"
        column: 1
    }
    ParallelAxis {
        name: "Amount"
        column: 2
    }
    ParallelAxis {
        name: "Score"
        column: 3
        kind: "category"
        categories: ["Excellent", "Good", "OK", "Bad"]
    }
    ParallelSeries {
        lineWidth: 4
        rows: [[12.99, 100, 82, "Good"], [9.99, 80, 77, "OK"], [20, 120, 60, "Excellent"]]
    }
}
