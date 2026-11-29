// ECharts example radar: two budgets over six indicators.
import Ljos.Charts

Demo {
    Legend {
        top: "5"
        names: ["Allocated Budget", "Actual Spending"]
    }
    Tooltip {
        trigger: "item"
    }
    RadarAxes {
        indicators: [{ name: "Sales", max: 6500 }, { name: "Administration", max: 16000 }, { name: "Information Technology", max: 30000 }, { name: "Customer Support", max: 38000 }, { name: "Development", max: 52000 }, { name: "Marketing", max: 25000 }]
    }
    RadarSeries {
        name: "Budget vs spending"
        rows: [{ name: "Allocated Budget", value: [4200, 3000, 20000, 35000, 50000, 18000] }, { name: "Actual Spending", value: [5000, 14000, 28000, 26000, 42000, 21000] }]
    }
}
