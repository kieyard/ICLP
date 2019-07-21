import tkinter as tk 
import DragAndDropFrames as DnDF 
import Setup_Palette


def function():
	print("function called")


'''ButtonDict = {
"Colour Frame" : (function,0,0),
"Blank Frame" : (function,1,0),
"Clear Canvas" : (function,0,1)
}'''


class MakeFrameAndButtons():
	def __init__ (self, master, name, relx, rely, relwidth, relheight, rows, columns, buttondict, *args, **kwargs):
		self.master = master
		self.name = name
		self.relx = relx
		self.rely = rely
		self.relwidth = relwidth
		self.relheight = relheight
		self.columns = columns
		self.rows = rows
		self.buttondict = buttondict
		self.MakeFrame()
		self.MakeButtons()

	def MakeFrame(self):
		#global self.name
		self.name = DnDF.DnDFrame(self.master, bg = Setup_Palette.FRAME_COLOUR, highlightbackground = Setup_Palette.FRAME_BORDER_COLOUR, highlightthickness=5)
		self.name.place(relx = self.relx, rely = self.rely, relwidth = self.relwidth, relheight = self.relheight)

	def MakeButtons(self):
		for key in self.buttondict:
			button = tk.Button(self.name, text = key, bg = Setup_Palette.BUTTON_COLOUR, fg = Setup_Palette.BUTTON_TEXT_COLOUR, bd = Setup_Palette.BUTTON_BORDER_SIZE, command =  self.buttondict[key][0])
			button.place(relx = self.buttondict[key][1]/self.columns , rely = self.buttondict[key][2]/self.rows, relwidth = 1/self.columns, relheight = 1/self.rows)
			


'''if __name__ == '__main__':
	Setup_Palette.OpenSettings()
	Setup_Palette.AssignSettings()

	root = tk.Tk()
	root.title("Intergrated Circuit Layout Program")
	root.config(width = Setup_Palette.ROOT_WIDTH, height = Setup_Palette.ROOT_HEIGHT)

	MakeFrameAndButtons(root, "ToolsFrame", 0,0,1,0.3,3,10,ButtonDict)

	root.mainloop()'''