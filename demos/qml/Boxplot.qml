// A boxplot of five already-summarised samples: min, Q1, median, Q3, max.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    CategoryAxis {
        categories: ["A", "B", "C", "D", "E"]
    }
    ValueAxis {}
    BoxplotSeries {
        name: "boxplot"
        min: [655, 672.5, 780, 621.25, 713.75]
        q1: [850, 800, 840, 767.5, 807.5]
        median: [940, 845, 855, 815, 810]
        q3: [980, 885, 880, 865, 870]
        max: [1175, 1012.5, 940, 1011.25, 963.75]
    }
}
