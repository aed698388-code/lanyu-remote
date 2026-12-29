import 'package:flutter_test/flutter_test.dart';
import 'package:lan_remote_client/main.dart';
import 'package:shared_preferences/shared_preferences.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('connection screen shows Chinese pairing form', (tester) async {
    SharedPreferences.setMockInitialValues({});
    await tester.pumpWidget(const LanRemoteApp());
    await tester.pumpAndSettle();

    expect(find.text('局域网高清远控'), findsOneWidget);
    expect(find.text('主机局域网 IP'), findsOneWidget);
    expect(find.text('配对 PIN'), findsOneWidget);
    expect(find.text('连接主机'), findsOneWidget);
  });
}
