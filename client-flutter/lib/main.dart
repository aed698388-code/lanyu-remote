import 'package:material_ui/material_ui.dart';

import 'screens/connect_screen.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const LanRemoteApp());
}

class LanRemoteApp extends StatelessWidget {
  const LanRemoteApp({super.key});

  @override
  Widget build(BuildContext context) {
    final scheme = ColorScheme.fromSeed(
      seedColor: const Color(0xFF3D8BFF),
      brightness: Brightness.dark,
    );
    return MaterialApp(
      title: '局域网高清远控',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        colorScheme: scheme,
        useMaterial3: true,
        scaffoldBackgroundColor: const Color(0xFF0E1116),
        inputDecorationTheme: const InputDecorationTheme(
          border: OutlineInputBorder(),
        ),
      ),
      home: const ConnectScreen(),
    );
  }
}
