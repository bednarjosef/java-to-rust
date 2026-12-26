import java.util.ArrayList;
import java.util.List;

/** Lists and arrays that begin with empty rows. */
public class EmptyRows {
    static List<List<Integer>> rows(int last) {
        List<List<Integer>> rows = new ArrayList<>();
        for (int i = 0; i <= last; i++) {
            rows.add(new ArrayList<>());
        }
        return rows;
    }

    static String zigzag(String text, int height) {
        StringBuilder[] rails = new StringBuilder[height];
        for (int i = 0; i < height; i++) {
            rails[i] = new StringBuilder();
        }
        for (int i = 0; i < text.length(); i++) {
            int round = i % (2 * height - 2);
            rails[Math.min(round, 2 * height - 2 - round)].append(text.charAt(i));
        }
        StringBuilder all = new StringBuilder();
        for (StringBuilder rail : rails) {
            all.append(rail);
        }
        return all.toString();
    }

    static List<List<String>> beside(List<String> names) {
        List<List<String>> beside = new ArrayList<>();
        for (int i = 0; i < names.size(); i++) {
            beside.add(new ArrayList<>());
        }
        for (int i = 1; i < names.size(); i++) {
            beside.get(i).add(names.get(i - 1));
            beside.get(i - 1).add(names.get(i));
        }
        return beside;
    }

    public static void main(String[] args) {
        List<List<Integer>> rows = rows(4);
        for (int n = 0; n < 12; n++) {
            rows.get(n % rows.size()).add(n);
        }
        System.out.println(rows + " " + rows(0));
        List<List<Integer>> fixed = new ArrayList<>();
        for (int i = 0; i <= 2; i++) {
            fixed.add(new ArrayList<>());
        }
        fixed.get(2).add(7);
        System.out.println(fixed);
        System.out.println(zigzag("the quick brown fox", 3));
        System.out.println(beside(List.of("a", "b", "c")));
    }
}
