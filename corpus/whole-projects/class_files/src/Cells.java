import java.io.*;
import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.util.*;

public class Cells {
    static int[][] load(String name) {
        try (InputStream stream = Cells.class.getResourceAsStream(name)) {
            if (stream == null) {
                throw new IllegalArgumentException("no " + name);
            }
            return parse(new BufferedReader(new InputStreamReader(stream, StandardCharsets.UTF_8)), name);
        } catch (IOException e) {
            throw new UncheckedIOException("cannot read " + name, e);
        }
    }

    static int[][] parse(BufferedReader reader, String source) throws IOException {
        List<int[]> rows = new ArrayList<>();
        String line;
        int number = 0;
        while ((line = reader.readLine()) != null) {
            number++;
            String trimmed = line.trim();
            if (trimmed.isEmpty() || trimmed.charAt(0) == '#') {
                continue;
            }
            String[] parts = trimmed.split("\\s+");
            int[] row = new int[parts.length];
            for (int i = 0; i < parts.length; i++) {
                try {
                    row[i] = Integer.parseInt(parts[i]);
                } catch (NumberFormatException e) {
                    throw new IllegalArgumentException(source + " line " + number + ": " + parts[i], e);
                }
            }
            rows.add(row);
        }
        return rows.toArray(new int[0][]);
    }

    static int atoi(String digits) {
        BigInteger value = new BigInteger(digits);
        BigInteger max = BigInteger.valueOf(Long.MAX_VALUE);
        return (int) (value.compareTo(max) > 0 ? Long.MAX_VALUE : value.longValue());
    }

    static BigInteger factorial(int n) {
        BigInteger product = BigInteger.ONE;
        for (int i = 2; i <= n; i++) {
            product = product.multiply(BigInteger.valueOf(i));
        }
        return product;
    }

    public static void main(String[] args) throws IOException {
        int sum = 0;
        for (int[] row : load("/arena/cells.txt")) {
            for (int cell : row) {
                sum += cell;
            }
            System.out.println(Arrays.toString(row));
        }
        System.out.println(sum);
        try {
            load("/arena/other.txt");
        } catch (IllegalArgumentException e) {
            System.out.println("missing");
        }
        System.out.println(atoi("123") + " " + atoi("99999999999999999999999"));
        System.out.println(factorial(30) + " " + factorial(30).mod(BigInteger.valueOf(1000007)));
        BufferedReader text = new BufferedReader(new StringReader("name,size\na,1\nb,2"));
        String header = text.readLine();
        System.out.println("header " + header);
        for (String line = text.readLine(); line != null; line = text.readLine()) {
            System.out.println(line.split(",")[1]);
        }
    }
}
