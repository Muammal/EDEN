// A small window to practise on. It opens without taking the focus.
using System;
using System.Drawing;
using System.IO;
using System.Windows.Forms;

public class Form1 : Form
{
    protected override bool ShowWithoutActivation { get { return true; } }

    public Form1(string log)
    {
        Text = "Eden practice form";
        Size = new Size(380, 420);
        StartPosition = FormStartPosition.Manual;
        Location = new Point(40, 40);
        Action<string> note = line => File.AppendAllText(log, line + "\n");
        var name = new TextBox { Location = new Point(100, 12), Width = 230, AccessibleName = "Name" };
        var password = new TextBox { Location = new Point(100, 44), Width = 230, AccessibleName = "Password", UseSystemPasswordChar = true, Text = "hunter2" };
        var large = new CheckBox { Text = "Large text", Location = new Point(100, 76) };
        var save = new Button { Text = "Save draft", Location = new Point(100, 144), Width = 100 };
        var send = new Button { Text = "Send", Location = new Point(210, 144), Width = 100 };
        var more = new Button { Text = "More", Location = new Point(100, 176), Width = 100 };
        var state = new Label { Text = "Nothing saved yet", Location = new Point(12, 210), Width = 330 };
        var list = new ListBox { Location = new Point(12, 240), Size = new Size(330, 80), AccessibleName = "Items" };
        for (int i = 1; i <= 60; i++) list.Items.Add("Item " + i);
        save.Click += (a, b) => { state.Text = "Saved " + name.Text; note("saved " + name.Text + ", large " + large.Checked); };
        send.Click += (a, b) => { state.Text = "Sent " + name.Text; note("sent " + name.Text); };
        more.Click += (a, b) => BeginInvoke((Action)(() =>
        {
            var dialog = new Form { Text = "More options", Size = new Size(300, 160), StartPosition = FormStartPosition.CenterParent };
            var ok = new Button { Text = "Use defaults", Location = new Point(20, 20), Width = 140 };
            ok.Click += (c, d) => { note("defaults"); dialog.Close(); };
            dialog.Controls.Add(ok);
            dialog.ShowDialog(this);
        }));
        Controls.AddRange(new Control[] { name, password, large, save, send, more, state, list });
    }

    [STAThread]
    public static void Main(string[] args)
    {
        Application.EnableVisualStyles();
        Application.Run(new Form1(args[0]));
    }
}
