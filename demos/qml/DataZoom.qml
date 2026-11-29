// A long series with an inside zoom and a slider under the grid.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "axis"
    }
    CategoryAxis {
        categories: Array.from({ length: 200 }, (_, i) => "D" + (i + 1))
        boundaryGap: false
    }
    ValueAxis {}
    DataZoom {
        kind: "inside"
        start: 20
        end: 60
    }
    DataZoom {
        kind: "slider"
        start: 20
        end: 60
    }
    LineSeries {
        name: "Signal"
        showSymbol: false
        values: Array.from({ length: 200 }, (_, i) => Math.round(200 + 80 * Math.sin(i / 9) + 40 * Math.sin(i / 3.7)))
        area: true
    }
}
