import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;

/** A prompt that answers each line until there are no more. */
public class AsksForLines {
    static int answered;

    static String answer(String line) {
        answered++;
        return line.isBlank() ? "nothing" : line.trim().toUpperCase();
    }

    public static void main(String[] args) throws IOException {
        InputStreamReader input = new InputStreamReader(System.in);
        BufferedReader reader = new BufferedReader(input);
        for (;;) {
            System.out.print("> ");
            String line = reader.readLine();
            if (line == null) break;
            System.out.println(answer(line));
        }
        System.out.println(answered);
    }
}
