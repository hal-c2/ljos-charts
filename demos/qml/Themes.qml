// A theme from the app's palette: its colours over the light or dark base.
import Ljos.Charts

Demo {
    id: demo
    theme: demo.dark ? "dark" : "light"
    palette: demo.dark ? ["#7aa2f7", "#9ece6a", "#e0af68", "#f7768e"]
                       : ["#2f5bd3", "#2e8540", "#b26a00", "#c8324b"]
    backgroundColor: demo.dark ? "#1a1b26" : "#fbfbfd"
    textColor: demo.dark ? "#c0caf5" : "#1f2330"
    Title {
        text: "Palette"
    }
    Legend {}
    Tooltip {
        trigger: "axis"
    }
    CategoryAxis {
        categories: ["A", "B", "C", "D", "E"]
    }
    ValueAxis {}
    BarSeries {
        name: "One"
        values: [5, 20, 36, 10, 10]
    }
    BarSeries {
        name: "Two"
        values: [15, 10, 26, 20, 5]
    }
    LineSeries {
        name: "Three"
        values: [10, 15, 30, 18, 12]
    }
    LineSeries {
        name: "Four"
        smooth: true
        values: [3, 8, 12, 25, 22]
    }
}
