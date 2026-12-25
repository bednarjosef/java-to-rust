import java.util.List;
import java.util.PriorityQueue;

/** A queue of numbers that gives the least one first, and from which one of them is taken by its value. */
public class Costs {
    public static void main(String[] args) {
        PriorityQueue<Double> costs = new PriorityQueue<>(List.of(2.5, 0.25, 9.0));
        costs.addAll(List.of(1.5, 3.5));
        System.out.println(costs.remove(9.0) + " " + costs.remove(8.0) + " " + costs.size());
        PriorityQueue<String> names = new PriorityQueue<>(List.of("oak", "elm", "ash"));
        System.out.println(names.remove("elm") + " " + names.contains("elm") + " " + names.contains("oak"));
        while (!costs.isEmpty()) {
            System.out.print(costs.poll() + " ");
        }
        System.out.println(names.poll());
    }
}
