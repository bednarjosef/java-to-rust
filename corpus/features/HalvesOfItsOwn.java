/** A sorter whose steps are given the array that the object has, and write into it by its other name. */
public class HalvesOfItsOwn {
    private int[] numbers;
    private int written;

    void sort(int[] given) {
        numbers = new int[given.length];
        for (int i = 0; i < given.length; i++) {
            numbers[i] = given[i];
        }
        halve(numbers, 0, numbers.length - 1);
        for (int i = 0; i < given.length; i++) {
            given[i] = numbers[i];
        }
    }

    private void halve(int[] all, int from, int to) {
        if (from >= to) {
            return;
        }
        int middle = (from + to) / 2;
        halve(all, from, middle);
        halve(all, middle + 1, to);
        join(all, from, middle, to);
    }

    private void join(int[] all, int from, int middle, int to) {
        int[] both = new int[to - from + 1];
        int left = from;
        int right = middle + 1;
        int n = 0;
        while (left <= middle && right <= to) {
            both[n++] = all[left] <= all[right] ? all[left++] : all[right++];
        }
        while (left <= middle) {
            both[n++] = all[left++];
        }
        while (right <= to) {
            both[n++] = all[right++];
        }
        for (int i = from; i <= to; i++) {
            if (all[i] != both[i - from]) {
                numbers[i] = both[i - from];
                written++;
            }
        }
    }

    public static void main(String[] args) {
        HalvesOfItsOwn sorter = new HalvesOfItsOwn();
        for (int[] some : new int[][] {{5, 2, 9, 1, 7, 3}, {2, 1}, {4}, {1, 2, 3, 3}}) {
            sorter.sort(some);
            StringBuilder text = new StringBuilder();
            for (int n : some) {
                text.append(n).append(' ');
            }
            System.out.println(text + "after " + sorter.written);
        }
    }
}
