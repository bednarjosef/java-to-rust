import java.io.*;
import java.util.*;

public class LinesAndWords {
    public static void main(String[] args) throws IOException {
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in));
        int n = Integer.parseInt(in.readLine().trim());
        long sum = 0;
        for (int i = 0; i < n; i++) {
            StringTokenizer t = new StringTokenizer(in.readLine());
            while (t.hasMoreTokens()) {
                sum += Long.parseLong(t.nextToken());
            }
        }
        System.out.println(sum);
        Map<String, Integer> seen = new TreeMap<>();
        String line;
        while ((line = in.readLine()) != null) {
            for (String w : line.split("\\s+")) {
                if (!w.isEmpty()) {
                    seen.merge(w.toLowerCase(), 1, Integer::sum);
                }
            }
        }
        for (Map.Entry<String, Integer> e : seen.entrySet()) {
            System.out.println(e.getKey() + " " + e.getValue());
        }
        System.out.printf("%d words%n", seen.size());
    }
}
